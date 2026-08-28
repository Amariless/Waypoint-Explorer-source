// "Compartir" — Linux no tiene un share sheet universal como
// Android/iOS, así que se arma a mano con lo que SÍ existe de verdad acá:
// correo (xdg-email), Bluetooth (bluedevil) y KDE Connect (mandarlo al
// celular vinculado). Queda afuera WhatsApp: ni su cliente de escritorio
// ni WhatsApp Web tienen ningún mecanismo de línea de comandos ni
// protocolo público para adjuntar un archivo local — no hay como
// integrarlo de verdad, y fingir que "comparte" abriendo la web sin el
// archivo adjunto sería peor que no ofrecerlo.

import { api } from "../lib/invoke";
import type { MenuEntry } from "./context-menu";

export async function getShareEntries(path: string): Promise<MenuEntry[]> {
  const entries: MenuEntry[] = [
    {
      type: "item",
      label: "Por correo electrónico…",
      iconName: "fileText",
      onClick: () => api.shareViaEmail(path).catch((e) => alert(String(e))),
    },
    {
      type: "item",
      label: "Por Bluetooth…",
      iconName: "externalLink",
      onClick: () => api.shareViaBluetooth(path).catch((e) => alert(`No se pudo enviar por Bluetooth: ${e}`)),
    },
  ];

  const devices = await api.listKdeConnectDevices().catch(() => []);
  if (devices.length > 0) {
    entries.push({
      type: "submenu",
      label: "Enviar al celular (KDE Connect)",
      iconName: "externalLink",
      getEntries: () =>
        devices.map((d) => ({
          type: "item" as const,
          label: d.name,
          onClick: () => api.shareViaKdeconnect(path, d.id).catch((e) => alert(`No se pudo enviar: ${e}`)),
        })),
    });
  }

  return entries;
}
