// Datos de entorno resueltos de forma async al arrancar (home real del
// usuario vía @tauri-apps/api/path). Ojo: leer `env.home` en el TOP LEVEL
// de un módulo se ejecuta antes de que main.ts termine de resolverlo — hay
// que leerlo siempre adentro de una función, nunca al importar el archivo.
export const env = {
  home: "/",
};

export function setHome(path: string) {
  env.home = path;
}
