// Datos de entorno resueltos de forma async al arrancar (home real del
// usuario, carpetas especiales, apps instaladas para la vista simple). Ojo:
// leer cualquier campo de `env` en el TOP LEVEL de un módulo se ejecuta
// antes de que main.ts termine de resolverlo — hay que leerlo siempre
// adentro de una función, nunca al importar el archivo.

import type { AppGroup, UserDirs } from "./types";

export const env = {
  home: "/",
  userDirs: null as UserDirs | null,
  installedGroups: [] as AppGroup[],
};

export function setHome(path: string) {
  env.home = path;
}

export function setUserDirs(dirs: UserDirs) {
  env.userDirs = dirs;
}

export function setInstalledGroups(groups: AppGroup[]) {
  env.installedGroups = groups;
}
