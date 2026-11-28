import createClient from "openapi-fetch";
import type { components, paths } from "./schema";

export const api = createClient<paths>({ baseUrl: window.location.origin });

export type Me = components["schemas"]["MeResponse"];
export type Property = components["schemas"]["PropertyResponse"];
export type Member = components["schemas"]["MemberResponse"];
export type Role = components["schemas"]["Role"];
export type Room = components["schemas"]["RoomResponse"];
export type Device = components["schemas"]["DeviceResponse"];
export type PublishStatus = components["schemas"]["PublishStatusResponse"];
export type Media = components["schemas"]["MediaRef"];
export type Menu = components["schemas"]["MenuResponse"];
export type MenuType = components["schemas"]["MenuType"];
export type Content = components["schemas"]["ContentResponse"];
export type ContentType = components["schemas"]["ContentType"];
export type Template = components["schemas"]["LayoutTemplate"];
export type Category = components["schemas"]["ChannelCategory"];
export type Channel = components["schemas"]["ChannelResponse"];
export type Protocol = components["schemas"]["Protocol"];
export type Source = components["schemas"]["SourceResponse"];
export type SourceMode = components["schemas"]["SourceMode"];
export type Assignment = components["schemas"]["AssignmentResponse"];
export type AssignmentRequest = components["schemas"]["AssignmentRequest"];
export type AssignmentScope = components["schemas"]["AssignmentScope"];
export type DeviceProfile = components["schemas"]["ProfileResponse"];
export type ImportResult = components["schemas"]["ImportResponse"];

export const roleLabel: Record<Role, string> = {
  super_admin: "Super admin",
  owner: "Owner",
  admin: "Admin",
  staff: "Staf front desk",
};

export const OFFLINE_MESSAGE =
  "Server belum bisa dihubungi. Periksa koneksi Anda, lalu coba lagi.";

/** Pesan dari format error API: {"error":{"code","message"}}. */
export function errorMessage(error: unknown): string {
  const message = (error as { error?: { message?: unknown } } | undefined)?.error?.message;
  return typeof message === "string" ? message : OFFLINE_MESSAGE;
}

/** Tiga langkah: minta alamat upload, kirim file, lalu minta server memeriksanya. */
export async function uploadImage(
  propertyId: string,
  file: File,
): Promise<{ media: Media } | { error: string }> {
  try {
    const ticket = await api.POST("/api/v1/properties/{property_id}/media/uploads", {
      params: { path: { property_id: propertyId } },
      body: { mime: file.type, sizeBytes: file.size },
    });
    if (!ticket.data) return { error: errorMessage(ticket.error) };
    const sent = await fetch(ticket.data.uploadUrl, { method: "PUT", body: file });
    if (!sent.ok) {
      return { error: errorMessage(await sent.json().catch(() => undefined)) };
    }
    const done = await api.POST("/api/v1/properties/{property_id}/media/{media_id}/complete", {
      params: { path: { property_id: propertyId, media_id: ticket.data.mediaId } },
    });
    return done.data ? { media: done.data } : { error: errorMessage(done.error) };
  } catch {
    return { error: OFFLINE_MESSAGE };
  }
}
