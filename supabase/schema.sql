-- Tabla de la cuenta del launcher: una fila por instancia y usuario.
-- Pégalo en Supabase > SQL Editor > New query y pulsa Run. Se puede ejecutar más de una vez.
--
-- Solo guarda metadatos (nombre, versión, loader, modpack de origen, RAM).
-- Nada de mundos, mods ni tokens de Microsoft.

create table if not exists public.launcher_instances (
  user_id      uuid        not null references auth.users (id) on delete cascade,
  instance_key text        not null check (char_length(instance_key) between 1 and 128),
  data         jsonb       not null check (pg_column_size(data) < 16384),
  updated_at   timestamptz not null default now(),
  primary key (user_id, instance_key)
);

alter table public.launcher_instances enable row level security;

-- Cada usuario solo ve y toca sus propias filas.
drop policy if exists "own rows" on public.launcher_instances;
create policy "own rows" on public.launcher_instances
  for all to authenticated
  using ((select auth.uid()) = user_id)
  with check ((select auth.uid()) = user_id);

-- updated_at lo pone el servidor en cada cambio.
create or replace function public.launcher_touch() returns trigger
language plpgsql set search_path = '' as $$
begin
  new.updated_at := now();
  return new;
end $$;

drop trigger if exists launcher_touch on public.launcher_instances;
create trigger launcher_touch before insert or update on public.launcher_instances
  for each row execute function public.launcher_touch();

grant select, insert, update, delete on public.launcher_instances to authenticated;

-- Estadísticas de juego: una fila por instancia y PC. Cada PC sube las suyas y al
-- consultarlas se suman, así dos PCs nunca se pisan. Se puede ejecutar más de una vez.
create table if not exists public.launcher_stats (
  user_id      uuid        not null references auth.users (id) on delete cascade,
  instance_key text        not null check (char_length(instance_key) between 1 and 128),
  device_id    text        not null check (char_length(device_id) between 1 and 64),
  data         jsonb       not null check (pg_column_size(data) < 16384),
  updated_at   timestamptz not null default now(),
  primary key (user_id, instance_key, device_id)
);

alter table public.launcher_stats enable row level security;

drop policy if exists "own rows" on public.launcher_stats;
create policy "own rows" on public.launcher_stats
  for all to authenticated
  using ((select auth.uid()) = user_id)
  with check ((select auth.uid()) = user_id);

drop trigger if exists launcher_touch on public.launcher_stats;
create trigger launcher_touch before insert or update on public.launcher_stats
  for each row execute function public.launcher_touch();

grant select, insert, update, delete on public.launcher_stats to authenticated;
