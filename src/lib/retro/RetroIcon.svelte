<script lang="ts" module>
  // Iconos planos a color (24×24) para las barras del modo retro. Dibujados para Ferrite.
  const ART = {
    add: '<rect x="2" y="2" width="20" height="20" rx="3" fill="#5fae3c"/><path d="M12 6.5v11M6.5 12h11" stroke="#fff" stroke-width="3"/>',
    folder: '<path d="M2 5a2 2 0 0 1 2-2h5l2.5 3H20a2 2 0 0 1 2 2v3H2z" fill="#c98f2b"/><rect x="2" y="8.5" width="20" height="12.5" rx="2" fill="#f0bd4f"/>',
    settings: '<path d="M19.1 9.2L22.3 9.5L22.3 14.5L19.1 14.8L19.0 15.0L21.0 17.5L17.5 21.0L15.0 19.0L14.8 19.1L14.5 22.3L9.5 22.3L9.2 19.1L9.0 19.0L6.5 21.0L3.0 17.5L5.0 15.0L4.9 14.8L1.7 14.5L1.7 9.5L4.9 9.2L5.0 9.0L3.0 6.5L6.5 3.0L9.0 5.0L9.2 4.9L9.5 1.7L14.5 1.7L14.8 4.9L15.0 5.0L17.5 3.0L21.0 6.5L19.0 9.0z" fill="#8fa3b5"/><circle cx="12" cy="12" r="3.4" fill="#313131"/>',
    help: '<circle cx="12" cy="12" r="10" fill="#3f8fd2"/><path d="M9 9.500a3 3 0 1 1 4.5 2.600c-1 .6-1.5 1.1-1.5 2.2" stroke="#fff" stroke-width="2.2" fill="none"/><circle cx="12" cy="17.5" r="1.4" fill="#fff"/>',
    update: '<circle cx="12" cy="12" r="10" fill="#5fae3c"/><path d="M12 6v8M8 11l4 4 4-4M7.5 18h9" stroke="#fff" stroke-width="2.2" fill="none"/>',
    cat: '<path d="M4 3l4.5 4h7L20 3v11a8 7.5 0 0 1-16 0z" fill="#d98a3d"/><path d="M8 11v2M16 11v2" stroke="#2b1b0d" stroke-width="2"/><path d="M10.5 15.500h3L12 17z" fill="#2b1b0d"/>',
    user: '<rect x="3" y="3" width="18" height="18" fill="#b9855f"/><path d="M3 3h18v5h-2v2h-2V8H7v2H5V8H3z" fill="#4a2f1b"/><path d="M6 12h4v2H6zM14 12h4v2h-4z" fill="#fff"/><path d="M8 12h2v2H8zM14 12h2v2h-2z" fill="#4b3a9b"/><path d="M9 17h6v2H9z" fill="#7c4a30"/>',
    launch: '<path d="M5 2.500v19L21 12z" fill="#5fae3c"/>',
    kill: '<path d="M7.5 2h9L22 7.500v9L16.5 22h-9L2 16.500v-9z" fill="#d4483b"/><path d="M8 8l8 8M16 8l-8 8" stroke="#fff" stroke-width="2.6"/>',
    edit: '<path d="M3 21l1.2-5L15.5 4.700l3.8 3.800L8 19.800z" fill="#f0bd4f"/><path d="M15.5 4.700L17.7 2.500a1.5 1.5 0 0 1 2.1 0l1.7 1.700a1.5 1.5 0 0 1 0 2.100l-2.2 2.200z" fill="#d4483b"/><path d="M3 21l1.2-5L8 19.800z" fill="#f3dfc3"/>',
    group: '<path d="M12.5 2.500H21a1 1 0 0 1 1 1V12L12 22 2.5 12.500z" fill="#a86fd0"/><circle cx="17.5" cy="7" r="2" fill="#313131"/>',
    mods: '<path d="M12 2l9 4.500v11L12 22l-9-4.500v-11z" fill="#b9855f"/><path d="M12 2l9 4.5-9 4.5-9-4.500z" fill="#d9ab84"/><path d="M12 11l9-4.500v11L12 22z" fill="#8f5f3f"/>',
    backup: '<path d="M7 19a5 5 0 0 1-.6-10A6.5 6.5 0 0 1 19 10.2 4.5 4.5 0 0 1 18 19z" fill="#7fbfe8"/><path d="M12 17v-6M9 13l3-3 3 3" stroke="#1d4d70" stroke-width="2" fill="none"/>',
    copy: '<rect x="3" y="2" width="13" height="16" rx="1" fill="#8fa3b5"/><rect x="8" y="6" width="13" height="16" rx="1" fill="#e4ebf1"/><path d="M11 11h7M11 14h7M11 17h5" stroke="#8fa3b5" stroke-width="1.5"/>',
    delete: '<path d="M5 8h14l-1.2 14H6.200z" fill="#d4483b"/><path d="M3.5 4.500h5L9.5 2.500h5l1 2h5V7h-17z" fill="#a83329"/><path d="M9.5 11v8M14.5 11v8" stroke="#f4b7b1" stroke-width="1.6"/>',
    console: '<rect x="2" y="3" width="20" height="18" rx="2" fill="#1b1b1b" stroke="#8fa3b5" stroke-width="1.5"/><path d="M6 8.500l3.5 3.500L6 15.500M12 16h5" stroke="#96db59" stroke-width="2" fill="none"/>',
  } as const;
  export type RetroIconName = keyof typeof ART;
</script>

<script lang="ts">
  let { name, size = 20 }: { name: RetroIconName; size?: number } = $props();
</script>

<svg width={size} height={size} viewBox="0 0 24 24" fill="none" aria-hidden="true">{@html ART[name]}</svg>

<style>
  svg { flex: none; }
</style>
