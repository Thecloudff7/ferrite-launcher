// Órdenes de la línea «:» del modo terminal. Aquí solo se leen y se completan; las ejecuta TuiMain.
export const COMMANDS = {
  jugar: "Lanza la instancia",
  matar: "Cierra el juego a la fuerza",
  nueva: "Crea o importa una instancia",
  editar: "Abre el editor de la instancia",
  mods: "Mods, resource packs y shaders",
  copias: "Copias de mundos en la nube",
  renombrar: "Cambia el nombre: renombrar <nombre>",
  grupo: "La mueve de grupo: grupo <nombre>, o vacío para sacarla",
  copiar: "Duplica la instancia: copiar [nombre]",
  borrar: "Borra la instancia y su carpeta",
  favorita: "La marca o desmarca como favorita",
  carpeta: "Abre su carpeta",
  registro: "Registro completo del juego",
  estadisticas: "Tiempo jugado",
  ajustes: "Ajustes del launcher",
  cuentas: "Gestiona las cuentas",
  cuenta: "Cambia de cuenta: cuenta <nombre>",
  paleta: "Cambia de colores: paleta [nombre]",
  actualizar: "Busca una versión nueva de Ferrite",
  ayuda: "Teclas y órdenes",
  salir: "Vuelve al Ferrite de siempre",
} as const;

export type CommandName = keyof typeof COMMANDS;
export const NAMES = Object.keys(COMMANDS) as CommandName[];

/** Costumbres de vim y nombres cortos. */
const ALIASES: Record<string, CommandName> = {
  q: "salir", "q!": "salir", wq: "salir", x: "salir", quit: "salir", exit: "salir",
  h: "ayuda", help: "ayuda", run: "jugar", kill: "matar", new: "nueva", rm: "borrar", cp: "copiar", mv: "renombrar",
  log: "registro", stats: "estadisticas",
};

const plain = (s: string) => s.normalize("NFD").replace(/[\u0300-\u036f]/g, "").toLowerCase();

/** Órdenes que empiezan por lo escrito. */
export function complete(text: string): CommandName[] {
  const start = plain(text.trimStart());
  return NAMES.filter((n) => n.startsWith(start));
}

/** Lee una orden. Vale un alias, el nombre entero o un principio que solo tenga una. */
export function parse(line: string): { name: CommandName; arg: string } | { error: string } | null {
  const text = line.trim();
  if (!text) return null;
  const [, word, arg] = /^(\S+)\s*(.*)$/.exec(text)!;
  const key = plain(word);
  const alias = Object.hasOwn(ALIASES, key) ? ALIASES[key] : undefined;
  if (alias) return { name: alias, arg };
  const found = complete(word);
  const exact = found.find((n) => n === key);
  if (exact || found.length === 1) return { name: exact ?? found[0], arg };
  return { error: found.length ? `¿Cuál? ${found.join(", ")}` : `No existe la orden «${word}». Con :ayuda las ves todas` };
}
