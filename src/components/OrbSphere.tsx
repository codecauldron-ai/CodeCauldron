interface OrbSphereProps {
  size?: "mini" | "compact" | "hero";
  active?: boolean;
  className?: string;
}

export function OrbSphere({
  size = "hero",
  active = false,
  className = "",
}: OrbSphereProps) {
  return (
    <span
      className={`orb-sphere orb-sphere--${size} ${active ? "is-active" : ""} ${className}`.trim()}
      aria-hidden="true"
    >
      <span className="orb-halo" />
      <span className="orb-core">
        <span className="orb-liquid" />
        <span className="orb-gloss" />
        <span className="orb-ember" />
      </span>
      <span className="orb-orbit">
        <span className="orb-satellite" />
      </span>
    </span>
  );
}
