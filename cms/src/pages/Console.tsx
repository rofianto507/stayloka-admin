import { useEffect, useState } from "react";
import { api, errorMessage, OFFLINE_MESSAGE, roleLabel, type Me } from "../api/client";
import { Logo } from "../Logo";
import { Branding } from "./Branding";
import { ChannelTv } from "./ChannelTv";
import { Contents } from "./Contents";
import { Feedback } from "./Feedback";
import { Home } from "./Home";
import { RoomsAndTv } from "./RoomsAndTv";

/** Menu mengikuti brand kit; yang belum dibuat ditandai dan tidak bisa dipilih. */
const MENU = [
  { label: "Beranda", page: "home" },
  { label: "Branding", page: "branding", needsAdmin: true },
  { label: "Konten", page: "contents", needsAdmin: true },
  { label: "Channel TV", page: "channels", needsAdmin: true },
  { label: "Kamar & TV", page: "rooms" },
  { label: "Pengguna" },
] as const;

type Page = "home" | "branding" | "contents" | "channels" | "rooms";

const ADMIN_PAGES: Page[] = ["branding", "contents", "channels"];

type Props = {
  me: Me;
  onChanged: () => Promise<void>;
  onSignedOut: () => void;
};

export function Console({ me, onChanged, onSignedOut }: Props) {
  const [selected, setSelected] = useState(me.properties[0]?.id);
  const [message, setMessage] = useState<string | null>(null);
  const [page, setPage] = useState<Page>("home");
  const property = me.properties.find((p) => p.id === selected) ?? me.properties[0];
  const isAdmin = property !== undefined && property.role !== "staff";
  // Staf yang berpindah properti tidak tertahan di halaman khusus admin.
  const current: Page = !isAdmin && ADMIN_PAGES.includes(page) ? "home" : page;

  // Pindah menu atau properti selalu mulai dari atas halaman.
  useEffect(() => {
    window.scrollTo(0, 0);
  }, [current, property?.id]);

  async function signOut() {
    setMessage(null);
    try {
      const { error, response } = await api.POST("/api/v1/auth/logout");
      // Jangan terlihat keluar jika sesi di server belum dicabut.
      if (response.ok) onSignedOut();
      else setMessage(errorMessage(error));
    } catch {
      setMessage(OFFLINE_MESSAGE);
    }
  }

  return (
    <div className="console">
      <aside className="sidebar">
        <Logo onDark />
        <nav aria-label="Menu utama">
          {MENU.filter((item) => isAdmin || !("needsAdmin" in item)).map((item) =>
            "page" in item ? (
              <button
                key={item.label}
                type="button"
                className={current === item.page ? "nav-item nav-item--active" : "nav-item"}
                aria-current={current === item.page ? "page" : undefined}
                onClick={() => setPage(item.page)}
              >
                {item.label}
              </button>
            ) : (
              <span key={item.label} className="nav-item nav-item--disabled" aria-disabled="true">
                {item.label}
                <small>Segera</small>
              </span>
            ),
          )}
        </nav>
        <div className="sidebar__account">
          <span title={me.email}>{me.email}</span>
          {property && <small>{roleLabel[property.role]}</small>}
          <button className="button button--ghost" onClick={() => void signOut()}>
            Keluar
          </button>
        </div>
      </aside>
      <main className="content">
        <Feedback error={message} onCloseError={() => setMessage(null)} />
        {property && me.properties.length > 1 && (
          <label className="property-picker">
            Properti
            <select value={property.id} onChange={(e) => setSelected(e.target.value)}>
              {me.properties.map((p) => (
                <option key={p.id} value={p.id}>
                  {p.organizationName} · {p.name}
                </option>
              ))}
            </select>
          </label>
        )}
        {property && current === "branding" && (
          <Branding key={property.id} propertyId={property.id} />
        )}
        {property && current === "contents" && (
          <Contents key={property.id} propertyId={property.id} />
        )}
        {property && current === "channels" && (
          <ChannelTv key={property.id} propertyId={property.id} />
        )}
        {property && current === "home" && (
          <Home key={property.id} propertyId={property.id} onChanged={onChanged} />
        )}
        {property && current === "rooms" && (
          <RoomsAndTv key={property.id} propertyId={property.id} role={property.role} />
        )}
        {!property && (
          <div className="card">
            <h2>Belum ada properti</h2>
            <p className="muted">
              Akun Anda belum terhubung ke properti mana pun. Hubungi pengelola Stayloka.
            </p>
          </div>
        )}
      </main>
    </div>
  );
}
