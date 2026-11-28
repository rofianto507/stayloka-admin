/** Lockup logo. Di latar gelap, bingkai ikon dan kata "stay" berwarna putih. */
export function Logo({ onDark = false }: { onDark?: boolean }) {
  return (
    <span className={onDark ? "logo logo--dark" : "logo"} role="img" aria-label="Stayloka">
      <img src={onDark ? "/stayloka-ikon-gelap.svg" : "/stayloka-ikon.svg"} alt="" />
      <span aria-hidden="true">
        stay<b>loka</b>
      </span>
    </span>
  );
}
