//! Prueba contra un proyecto de Supabase real. No se ejecuta por defecto:
//!
//! ```sh
//! MC_LAUNCHER_SUPABASE_URL=... MC_LAUNCHER_SUPABASE_KEY=... \
//! CLOUD_TEST_EMAIL=prueba@... CLOUD_TEST_PASSWORD=... \
//! cargo test -p launcher-core --test cloud_live -- --ignored --test-threads=1
//! ```
//!
//! Crea la cuenta si no existe (con "Confirm email" desactivado), sube una instancia,
//! la lee, la borra y cierra sesión.

use launcher_core::cloud::{Cloud, CloudConfig, CloudInstance, SignUp};
use launcher_core::instance::PackSource;

fn env(name: &str) -> String {
    std::env::var(name).unwrap_or_else(|_| panic!("falta {name}"))
}

#[tokio::test]
#[ignore]
async fn full_flow() {
    let cfg = CloudConfig::new(
        Some(env("MC_LAUNCHER_SUPABASE_URL")),
        Some(env("MC_LAUNCHER_SUPABASE_KEY")),
    )
    .unwrap();
    let cloud = Cloud::new(reqwest::Client::new(), cfg);
    let (email, password) = (env("CLOUD_TEST_EMAIL"), env("CLOUD_TEST_PASSWORD"));
    let now = 1_000;

    let s = match cloud.sign_in(&email, &password, now).await {
        Ok(s) => s,
        Err(_) => match cloud.sign_up(&email, &password, now).await.unwrap() {
            SignUp::Session(s) => s,
            SignUp::ConfirmEmail => panic!("el proyecto pide confirmar el correo"),
        },
    };
    let s = cloud.refresh(&s, now).await.unwrap();

    let item = CloudInstance {
        key: "prueba-live".into(),
        name: "Prueba".into(),
        group: Some("Modpacks".into()),
        version: "1.21.1".into(),
        loader: None,
        source: Some(PackSource::Modrinth {
            project_id: "p".into(),
            version_id: "v".into(),
        }),
        custom_loader: None,
        custom_loader_version: None,
        min_memory_mb: 512,
        max_memory_mb: 4096,
        extra_jvm_args: vec![],
        favorite: true,
        updated_at: now,
    };
    cloud.upsert(&s, std::slice::from_ref(&item)).await.unwrap();
    // Dos veces: la segunda tiene que sustituir, no duplicar
    let mut renamed = item.clone();
    renamed.name = "Prueba 2".into();
    cloud.upsert(&s, &[renamed]).await.unwrap();

    let list = cloud.list(&s).await.unwrap();
    let mine: Vec<_> = list.iter().filter(|i| i.key == "prueba-live").collect();
    assert_eq!(mine.len(), 1);
    assert_eq!(mine[0].name, "Prueba 2");
    assert_eq!(mine[0].source, item.source);

    cloud.delete(&s, "prueba-live").await.unwrap();
    assert!(
        !cloud
            .list(&s)
            .await
            .unwrap()
            .iter()
            .any(|i| i.key == "prueba-live")
    );
    cloud.sign_out(&s).await;
}

/// Cambia la contraseña y la deja como estaba; un código falso tiene que fallar.
#[tokio::test]
#[ignore]
async fn password_change() {
    let cfg = CloudConfig::new(
        Some(env("MC_LAUNCHER_SUPABASE_URL")),
        Some(env("MC_LAUNCHER_SUPABASE_KEY")),
    )
    .unwrap();
    let cloud = Cloud::new(reqwest::Client::new(), cfg);
    let (email, password) = (env("CLOUD_TEST_EMAIL"), env("CLOUD_TEST_PASSWORD"));
    let temp = format!("{password}-tmp");

    let s = cloud.sign_in(&email, &password, 0).await.unwrap();
    cloud.set_password(&s, &temp).await.unwrap();
    assert!(cloud.sign_in(&email, &password, 0).await.is_err());
    let s = cloud.sign_in(&email, &temp, 0).await.unwrap();
    cloud.set_password(&s, &password).await.unwrap();
    cloud.sign_in(&email, &password, 0).await.unwrap();

    let e = cloud
        .verify_recovery(&email, "000000", 0)
        .await
        .unwrap_err();
    assert_eq!(
        e.to_string(),
        "el código ha caducado o no es válido, pide otro"
    );
}
