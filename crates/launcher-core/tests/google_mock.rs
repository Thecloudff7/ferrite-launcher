//! Google Drive contra un servidor falso local: carpeta, subida reanudable en varios
//! trozos (con un fallo a mitad), lista, descarga y borrado.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use launcher_core::backup::google::{Endpoints, GoogleConfig, GoogleDrive};
use launcher_core::backup::{BackupMeta, Provider};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

#[derive(Default)]
struct Fake {
    folders: Vec<String>,
    /// id -> (metadatos json, bytes)
    files: HashMap<String, (serde_json::Value, Vec<u8>)>,
    pending: Option<(serde_json::Value, Vec<u8>, u64)>,
    puts: usize,
    failed_once: bool,
}

struct Req {
    method: String,
    target: String,
    headers: HashMap<String, String>,
    body: Vec<u8>,
}

async fn read_req(sock: &mut tokio::net::TcpStream) -> Option<Req> {
    let mut buf = vec![];
    let mut tmp = [0u8; 65536];
    let head_end = loop {
        let n = sock.read(&mut tmp).await.ok()?;
        if n == 0 {
            return None;
        }
        buf.extend_from_slice(&tmp[..n]);
        if let Some(p) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break p + 4;
        }
    };
    let head = String::from_utf8_lossy(&buf[..head_end]).to_string();
    let mut lines = head.lines();
    let mut first = lines.next()?.split_whitespace();
    let method = first.next()?.to_owned();
    let target = first.next()?.to_owned();
    let headers: HashMap<String, String> = lines
        .filter_map(|l| l.split_once(':'))
        .map(|(k, v)| (k.trim().to_lowercase(), v.trim().to_owned()))
        .collect();
    let len: usize = headers
        .get("content-length")
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);
    let mut body = buf[head_end..].to_vec();
    while body.len() < len {
        let n = sock.read(&mut tmp).await.ok()?;
        if n == 0 {
            break;
        }
        body.extend_from_slice(&tmp[..n]);
    }
    Some(Req {
        method,
        target,
        headers,
        body,
    })
}

fn resp(status: u16, extra: &[(&str, String)], body: &[u8]) -> Vec<u8> {
    let mut s = format!(
        "HTTP/1.1 {status} X\r\nContent-Length: {}\r\nConnection: close\r\n",
        body.len()
    );
    for (k, v) in extra {
        s.push_str(&format!("{k}: {v}\r\n"));
    }
    s.push_str("\r\n");
    let mut out = s.into_bytes();
    out.extend_from_slice(body);
    out
}

fn json(v: serde_json::Value) -> Vec<u8> {
    resp(
        200,
        &[("Content-Type", "application/json".into())],
        v.to_string().as_bytes(),
    )
}

fn handle(state: &Mutex<Fake>, base: &str, r: Req) -> Vec<u8> {
    let mut st = state.lock().unwrap();
    let url = reqwest::Url::parse(&format!("http://x{}", r.target)).unwrap();
    let q = |k: &str| {
        url.query_pairs()
            .find(|(a, _)| a == k)
            .map(|(_, v)| v.into_owned())
    };
    match (r.method.as_str(), url.path()) {
        ("GET", "/drive/v3/files") => {
            let query = q("q").unwrap_or_default();
            if query.contains("mimeType") {
                let files: Vec<_> = st
                    .folders
                    .iter()
                    .map(|id| serde_json::json!({ "id": id }))
                    .collect();
                json(serde_json::json!({ "files": files }))
            } else {
                assert!(query.contains("appProperties has"));
                let files: Vec<_> = st.files.values().map(|(m, _)| m.clone()).collect();
                json(serde_json::json!({ "files": files }))
            }
        }
        ("POST", "/drive/v3/files") => {
            let id = format!("folder{}", st.folders.len());
            st.folders.push(id.clone());
            json(serde_json::json!({ "id": id }))
        }
        ("POST", "/upload/drive/v3/files") => {
            assert_eq!(q("uploadType").as_deref(), Some("resumable"));
            let meta: serde_json::Value = serde_json::from_slice(&r.body).unwrap();
            assert_eq!(meta["parents"][0], "folder0");
            assert_eq!(meta["appProperties"]["rmcl"], "backup");
            let total: u64 = r.headers["x-upload-content-length"].parse().unwrap();
            st.pending = Some((meta, vec![], total));
            resp(200, &[("Location", format!("{base}/session/1"))], b"")
        }
        ("PUT", "/session/1") => {
            st.puts += 1;
            let range = r.headers["content-range"].clone();
            // Falla el segundo trozo una vez para probar la recuperación.
            if st.puts == 2 && !st.failed_once {
                st.failed_once = true;
                return resp(503, &[], b"");
            }
            let next_id = format!("file{}", st.files.len());
            let (meta, data, total) = st.pending.as_mut().unwrap();
            let total = *total;
            if let Some(rest) = range.strip_prefix("bytes */") {
                assert_eq!(rest.parse::<u64>().unwrap(), total);
            } else {
                let spec = range.strip_prefix("bytes ").unwrap();
                let (span, _) = spec.split_once('/').unwrap();
                let (start, end) = span.split_once('-').unwrap();
                let (start, end): (u64, u64) = (start.parse().unwrap(), end.parse().unwrap());
                assert_eq!(start as usize, data.len(), "trozo fuera de orden");
                assert_eq!(r.body.len() as u64, end - start + 1);
                data.extend_from_slice(&r.body);
            }
            if data.len() as u64 == total {
                let id = next_id;
                let mut m = meta.clone();
                m["id"] = id.clone().into();
                m["size"] = total.to_string().into();
                let bytes = std::mem::take(data);
                st.pending = None;
                st.files.insert(id, (m.clone(), bytes));
                json(m)
            } else if data.is_empty() {
                resp(308, &[], b"")
            } else {
                resp(
                    308,
                    &[("Range", format!("bytes=0-{}", data.len() - 1))],
                    b"",
                )
            }
        }
        ("GET", p) if p.starts_with("/drive/v3/files/") => {
            let id = &p["/drive/v3/files/".len()..];
            assert_eq!(q("alt").as_deref(), Some("media"));
            match st.files.get(id) {
                Some((_, bytes)) => resp(200, &[], bytes),
                None => resp(404, &[], b"{}"),
            }
        }
        ("DELETE", p) if p.starts_with("/drive/v3/files/") => {
            st.files.remove(&p["/drive/v3/files/".len()..]);
            resp(204, &[], b"")
        }
        other => panic!("petición inesperada {other:?}"),
    }
}

#[tokio::test]
async fn drive_flow_against_fake_server() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let state = Arc::new(Mutex::new(Fake::default()));
    {
        let (state, base) = (state.clone(), base.clone());
        tokio::spawn(async move {
            loop {
                let (mut sock, _) = listener.accept().await.unwrap();
                let (state, base) = (state.clone(), base.clone());
                tokio::spawn(async move {
                    if let Some(r) = read_req(&mut sock).await {
                        let out = handle(&state, &base, r);
                        let _ = sock.write_all(&out).await;
                    }
                });
            }
        });
    }

    let http = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .no_proxy()
        .build()
        .unwrap();
    let ep = Endpoints {
        auth: format!("{base}/auth"),
        token: format!("{base}/token"),
        revoke: format!("{base}/revoke"),
        api: format!("{base}/drive/v3"),
        upload: format!("{base}/upload/drive/v3"),
    };
    let cfg = GoogleConfig {
        client_id: "id".into(),
        client_secret: None,
    };
    let drive = Provider::GoogleDrive(GoogleDrive::with_endpoints(http, cfg, ep));

    // 8 MiB + algo: dos trozos
    let tmp = tempfile::tempdir().unwrap();
    let src = tmp.path().join("copia.zip");
    let data: Vec<u8> = (0..(8 * 1024 * 1024 + 12345))
        .map(|i| (i % 251) as u8)
        .collect();
    std::fs::write(&src, &data).unwrap();
    let meta = BackupMeta {
        instance_key: "pack".into(),
        instance_name: "Pack".into(),
        version: "1.21.1".into(),
        loader: Some("Fabric".into()),
        worlds: vec!["Survival".into()],
        configs: true,
        created_at: 100,
        raw_size: 1,
    };
    let last = Arc::new(Mutex::new((0u64, 0u64)));
    let l2 = last.clone();
    let up = drive
        .upload("tok", &src, "Pack.zip", &meta, &move |d, t| {
            *l2.lock().unwrap() = (d, t)
        })
        .await
        .unwrap();
    assert_eq!(up.size, data.len() as u64);
    assert_eq!(up.meta, meta);
    assert_eq!(
        *last.lock().unwrap(),
        (data.len() as u64, data.len() as u64)
    );
    assert!(state.lock().unwrap().failed_once);

    // La carpeta se reutiliza
    drive
        .upload("tok", &src, "Pack 2.zip", &meta, &|_, _| {})
        .await
        .unwrap();
    assert_eq!(state.lock().unwrap().folders.len(), 1);

    let list = drive.list("tok").await.unwrap();
    assert_eq!(list.len(), 2);

    let dest = tmp.path().join("bajada.zip");
    drive
        .download("tok", &up.id, &dest, &|_, _| {})
        .await
        .unwrap();
    assert_eq!(std::fs::read(&dest).unwrap(), data);

    drive.delete("tok", &up.id).await.unwrap();
    assert_eq!(drive.list("tok").await.unwrap().len(), 1);
    let err = drive
        .download("tok", &up.id, &dest, &|_, _| {})
        .await
        .unwrap_err();
    assert!(err.to_string().contains("Google Drive"), "{err}");
}
