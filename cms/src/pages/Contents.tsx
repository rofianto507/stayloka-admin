import { useCallback, useEffect, useState, type FormEvent } from "react";
import {
  api,
  errorMessage,
  OFFLINE_MESSAGE,
  type Content,
  type ContentType,
  type Media,
  type Menu,
  type MenuType,
} from "../api/client";
import { ImageField } from "./ImageField";
import { PublishBar } from "./PublishBar";

const MENU_TYPES: Record<MenuType, string> = {
  info: "Informasi",
  facilities: "Fasilitas",
  wifi: "Wi-Fi",
  promo: "Promo",
  apps: "Aplikasi",
  tv: "TV",
};

const CONTENT_TYPES: Record<ContentType, string> = {
  page: "Halaman info",
  banner: "Banner",
  promo: "Promo",
  facility: "Fasilitas",
  contact: "Kontak",
  wifi: "Wi-Fi",
  app_shortcut: "Pintasan aplikasi",
};

type MenuForm = {
  id?: string;
  type: MenuType;
  labelId: string;
  labelEn: string;
  sortOrder: number;
  enabled: boolean;
};

type ContentForm = {
  id?: string;
  type: ContentType;
  menuId: string;
  titleId: string;
  titleEn: string;
  textId: string;
  textEn: string;
  ssid: string;
  password: string;
  phone: string;
  packageName: string;
  media: Media | null;
  startsAt: string;
  endsAt: string;
  sortOrder: number;
  enabled: boolean;
};

const emptyMenu: MenuForm = {
  type: "info",
  labelId: "",
  labelEn: "",
  sortOrder: 1,
  enabled: true,
};

const emptyContent: ContentForm = {
  type: "page",
  menuId: "",
  titleId: "",
  titleEn: "",
  textId: "",
  textEn: "",
  ssid: "",
  password: "",
  phone: "",
  packageName: "",
  media: null,
  startsAt: "",
  endsAt: "",
  sortOrder: 1,
  enabled: true,
};

/** `datetime-local` memakai zona waktu komputer ini. */
function toLocalInput(iso: string | null | undefined): string {
  if (!iso) return "";
  const date = new Date(iso);
  return new Date(date.getTime() - date.getTimezoneOffset() * 60_000).toISOString().slice(0, 16);
}

const fromLocalInput = (value: string) => (value ? new Date(value).toISOString() : null);

function toContentForm(c: Content): ContentForm {
  const body = c.body as {
    text?: { id?: string; en?: string };
    ssid?: string;
    password?: string;
    phone?: string;
    packageName?: string;
  };
  return {
    id: c.id,
    type: c.type,
    menuId: c.menuId ?? "",
    titleId: c.title.id,
    titleEn: c.title.en ?? "",
    textId: body.text?.id ?? "",
    textEn: body.text?.en ?? "",
    ssid: body.ssid ?? "",
    password: body.password ?? "",
    phone: body.phone ?? "",
    packageName: body.packageName ?? "",
    media: c.media ?? null,
    startsAt: toLocalInput(c.startsAt),
    endsAt: toLocalInput(c.endsAt),
    sortOrder: c.sortOrder,
    enabled: c.enabled,
  };
}

function contentBody(f: ContentForm): Record<string, unknown> {
  switch (f.type) {
    case "wifi":
      return { ssid: f.ssid, password: f.password };
    case "contact":
      return { phone: f.phone };
    case "app_shortcut":
      return { packageName: f.packageName };
    default:
      return { text: { id: f.textId, en: f.textEn } };
  }
}

export function Contents({ propertyId }: { propertyId: string }) {
  const [menus, setMenus] = useState<Menu[] | null>(null);
  const [contents, setContents] = useState<Content[]>([]);
  const [menuForm, setMenuForm] = useState<MenuForm | null>(null);
  const [form, setForm] = useState<ContentForm | null>(null);
  const [deleting, setDeleting] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [uploading, setUploading] = useState(false);
  const [revision, setRevision] = useState(0);
  const [message, setMessage] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);

  const load = useCallback(async () => {
    const params = { path: { property_id: propertyId } };
    try {
      const [menuList, contentList] = await Promise.all([
        api.GET("/api/v1/properties/{property_id}/menus", { params }),
        api.GET("/api/v1/properties/{property_id}/contents", { params }),
      ]);
      if (!menuList.data) return setMessage(errorMessage(menuList.error));
      if (!contentList.data) return setMessage(errorMessage(contentList.error));
      setMenus(menuList.data);
      setContents(contentList.data);
    } catch {
      setMessage(OFFLINE_MESSAGE);
    }
  }, [propertyId]);

  useEffect(() => {
    void load();
  }, [load]);

  async function run(action: () => Promise<{ error?: unknown; response: Response }>) {
    setBusy(true);
    setMessage(null);
    setNotice(null);
    try {
      const { error, response } = await action();
      if (!response.ok) {
        setMessage(errorMessage(error));
        return false;
      }
      setNotice("Draft tersimpan. Terbitkan agar tampil di TV.");
      setRevision((n) => n + 1);
      await load();
      return true;
    } catch {
      setMessage(OFFLINE_MESSAGE);
      return false;
    } finally {
      setBusy(false);
      setDeleting(null);
    }
  }

  async function saveMenu(event: FormEvent) {
    event.preventDefault();
    if (!menuForm) return;
    const body = {
      type: menuForm.type,
      label: { id: menuForm.labelId, en: menuForm.labelEn },
      sortOrder: menuForm.sortOrder,
      enabled: menuForm.enabled,
    };
    const id = menuForm.id;
    const ok = await run(() =>
      id
        ? api.PUT("/api/v1/properties/{property_id}/menus/{menu_id}", {
            params: { path: { property_id: propertyId, menu_id: id } },
            body,
          })
        : api.POST("/api/v1/properties/{property_id}/menus", {
            params: { path: { property_id: propertyId } },
            body,
          }),
    );
    if (ok) setMenuForm(null);
  }

  async function saveContent(event: FormEvent) {
    event.preventDefault();
    if (!form) return;
    const body = {
      type: form.type,
      menuId: form.menuId || null,
      title: { id: form.titleId, en: form.titleEn },
      body: contentBody(form),
      mediaId: form.media?.id ?? null,
      startsAt: fromLocalInput(form.startsAt),
      endsAt: fromLocalInput(form.endsAt),
      sortOrder: form.sortOrder,
      enabled: form.enabled,
    };
    const id = form.id;
    const ok = await run(() =>
      id
        ? api.PUT("/api/v1/properties/{property_id}/contents/{content_id}", {
            params: { path: { property_id: propertyId, content_id: id } },
            body,
          })
        : api.POST("/api/v1/properties/{property_id}/contents", {
            params: { path: { property_id: propertyId } },
            body,
          }),
    );
    if (ok) setForm(null);
  }

  const removeMenu = (id: string) =>
    run(() =>
      api.DELETE("/api/v1/properties/{property_id}/menus/{menu_id}", {
        params: { path: { property_id: propertyId, menu_id: id } },
      }),
    );

  const removeContent = (id: string) =>
    run(() =>
      api.DELETE("/api/v1/properties/{property_id}/contents/{content_id}", {
        params: { path: { property_id: propertyId, content_id: id } },
      }),
    );

  const menuName = (id: string | null | undefined) =>
    menus?.find((m) => m.id === id)?.label.id ?? "Tanpa menu";

  function actions(id: string, onEdit: () => void, onDelete: () => void) {
    return deleting === id ? (
      <span className="actions">
        <button type="button" className="button" disabled={busy} onClick={onDelete}>
          Ya, hapus
        </button>
        <button type="button" className="link" onClick={() => setDeleting(null)}>
          Batal
        </button>
      </span>
    ) : (
      <span className="actions">
        <button type="button" className="link" onClick={onEdit}>
          Ubah
        </button>
        <button type="button" className="link" onClick={() => setDeleting(id)}>
          Hapus
        </button>
      </span>
    );
  }

  const text = (key: keyof ContentForm, label: string, required = false, max = 200) =>
    form && (
      <label>
        {label}
        <input
          required={required}
          maxLength={max}
          value={form[key] as string}
          onChange={(e) => setForm({ ...form, [key]: e.target.value })}
        />
      </label>
    );

  return (
    <>
      <header>
        <h1>Konten</h1>
        <p className="muted">Menu dan isinya. Urutan kecil tampil lebih dulu.</p>
      </header>
      <PublishBar propertyId={propertyId} refreshKey={String(revision)} />
      {message && (
        <p className="alert" role="alert">
          {message}
        </p>
      )}
      {notice && (
        <p className="notice" role="status">
          {notice}
        </p>
      )}

      <section className="card">
        <div className="section-head">
          <h2>Menu</h2>
          <button type="button" className="button" onClick={() => setMenuForm(emptyMenu)}>
            Tambah menu
          </button>
        </div>
        {menus === null ? (
          <p className="muted">Memuat…</p>
        ) : menus.length === 0 ? (
          <p className="muted">Belum ada menu.</p>
        ) : (
          <table>
            <thead>
              <tr>
                <th>Urutan</th>
                <th>Nama</th>
                <th>Jenis</th>
                <th>Status</th>
                <th>Tindakan</th>
              </tr>
            </thead>
            <tbody>
              {menus.map((m) => (
                <tr key={m.id}>
                  <td>{m.sortOrder}</td>
                  <td>{m.label.id}</td>
                  <td>{MENU_TYPES[m.type]}</td>
                  <td>{m.enabled ? "Aktif" : "Nonaktif"}</td>
                  <td>
                    {actions(
                      m.id,
                      () =>
                        setMenuForm({
                          id: m.id,
                          type: m.type,
                          labelId: m.label.id,
                          labelEn: m.label.en ?? "",
                          sortOrder: m.sortOrder,
                          enabled: m.enabled,
                        }),
                      () => void removeMenu(m.id),
                    )}
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        )}
      </section>

      {menuForm && (
        <form className="card" onSubmit={saveMenu}>
          <h2>{menuForm.id ? "Ubah menu" : "Tambah menu"}</h2>
          <div className="fields">
            <label>
              Jenis
              <select
                value={menuForm.type}
                onChange={(e) => setMenuForm({ ...menuForm, type: e.target.value as MenuType })}
              >
                {Object.entries(MENU_TYPES).map(([value, label]) => (
                  <option key={value} value={value}>
                    {label}
                  </option>
                ))}
              </select>
            </label>
            <label>
              Nama (Indonesia)
              <input
                required
                maxLength={60}
                value={menuForm.labelId}
                onChange={(e) => setMenuForm({ ...menuForm, labelId: e.target.value })}
              />
            </label>
            <label>
              Nama (Inggris, opsional)
              <input
                maxLength={60}
                value={menuForm.labelEn}
                onChange={(e) => setMenuForm({ ...menuForm, labelEn: e.target.value })}
              />
            </label>
            <label>
              Urutan
              <input
                type="number"
                min={0}
                max={9999}
                required
                value={menuForm.sortOrder}
                onChange={(e) => setMenuForm({ ...menuForm, sortOrder: Number(e.target.value) })}
              />
            </label>
          </div>
          <label className="check">
            <input
              type="checkbox"
              checked={menuForm.enabled}
              onChange={(e) => setMenuForm({ ...menuForm, enabled: e.target.checked })}
            />
            Aktif
          </label>
          <div className="actions">
            <button className="button" disabled={busy}>
              Simpan
            </button>
            <button type="button" className="link" onClick={() => setMenuForm(null)}>
              Batal
            </button>
          </div>
        </form>
      )}

      <section className="card">
        <div className="section-head">
          <h2>Isi konten</h2>
          <button type="button" className="button" onClick={() => setForm(emptyContent)}>
            Tambah konten
          </button>
        </div>
        {contents.length === 0 ? (
          <p className="muted">Belum ada konten.</p>
        ) : (
          <table>
            <thead>
              <tr>
                <th>Urutan</th>
                <th>Judul</th>
                <th>Jenis</th>
                <th>Menu</th>
                <th>Status</th>
                <th>Tindakan</th>
              </tr>
            </thead>
            <tbody>
              {contents.map((c) => (
                <tr key={c.id}>
                  <td>{c.sortOrder}</td>
                  <td>{c.title.id}</td>
                  <td>{CONTENT_TYPES[c.type]}</td>
                  <td>{menuName(c.menuId)}</td>
                  <td>{c.enabled ? "Aktif" : "Nonaktif"}</td>
                  <td>
                    {actions(
                      c.id,
                      () => setForm(toContentForm(c)),
                      () => void removeContent(c.id),
                    )}
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        )}
      </section>

      {form && (
        // `key` membuat field upload bersih saat berpindah konten.
        <form className="card" onSubmit={saveContent} key={form.id ?? "baru"}>
          <h2>{form.id ? "Ubah konten" : "Tambah konten"}</h2>
          <div className="fields">
            <label>
              Jenis
              <select
                value={form.type}
                onChange={(e) => setForm({ ...form, type: e.target.value as ContentType })}
              >
                {Object.entries(CONTENT_TYPES).map(([value, label]) => (
                  <option key={value} value={value}>
                    {label}
                  </option>
                ))}
              </select>
            </label>
            <label>
              Menu
              <select
                value={form.menuId}
                onChange={(e) => setForm({ ...form, menuId: e.target.value })}
              >
                <option value="">Tanpa menu</option>
                {menus?.map((m) => (
                  <option key={m.id} value={m.id}>
                    {m.label.id}
                  </option>
                ))}
              </select>
            </label>
          </div>
          <div className="fields">
            {text("titleId", "Judul (Indonesia)", true, 160)}
            {text("titleEn", "Judul (Inggris, opsional)", false, 160)}
          </div>

          {form.type === "wifi" && (
            <div className="fields">
              {text("ssid", "Nama jaringan (SSID)", true, 64)}
              {text("password", "Kata sandi Wi-Fi tamu", false, 64)}
            </div>
          )}
          {form.type === "contact" && text("phone", "Nomor telepon", true, 40)}
          {form.type === "app_shortcut" &&
            text("packageName", "Nama paket Android, contoh com.contoh.app", true)}
          {!["wifi", "contact", "app_shortcut"].includes(form.type) && (
            <>
              <label>
                Isi teks (Indonesia)
                <textarea
                  required
                  rows={4}
                  maxLength={4000}
                  value={form.textId}
                  onChange={(e) => setForm({ ...form, textId: e.target.value })}
                />
              </label>
              <label>
                Isi teks (Inggris, opsional)
                <textarea
                  rows={4}
                  maxLength={4000}
                  value={form.textEn}
                  onChange={(e) => setForm({ ...form, textEn: e.target.value })}
                />
              </label>
            </>
          )}

          <ImageField
            label="Gambar (opsional)"
            propertyId={propertyId}
            value={form.media}
            onChange={(media) => setForm((current) => current && { ...current, media })}
            onBusy={setUploading}
          />

          <div className="fields">
            <label>
              Tampil mulai (opsional)
              <input
                type="datetime-local"
                value={form.startsAt}
                onChange={(e) => setForm({ ...form, startsAt: e.target.value })}
              />
            </label>
            <label>
              Tampil sampai (opsional)
              <input
                type="datetime-local"
                value={form.endsAt}
                onChange={(e) => setForm({ ...form, endsAt: e.target.value })}
              />
            </label>
            <label>
              Urutan
              <input
                type="number"
                min={0}
                max={9999}
                required
                value={form.sortOrder}
                onChange={(e) => setForm({ ...form, sortOrder: Number(e.target.value) })}
              />
            </label>
          </div>
          <p className="muted">Jadwal memakai zona waktu komputer ini.</p>
          <label className="check">
            <input
              type="checkbox"
              checked={form.enabled}
              onChange={(e) => setForm({ ...form, enabled: e.target.checked })}
            />
            Aktif
          </label>
          <div className="actions">
            <button className="button" disabled={busy || uploading}>
              Simpan draft
            </button>
            <button type="button" className="link" onClick={() => setForm(null)}>
              Batal
            </button>
          </div>
        </form>
      )}
    </>
  );
}
