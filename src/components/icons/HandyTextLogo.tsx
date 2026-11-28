/**
 * Wordmark shown in the sidebar and on the onboarding Welcome screen.
 *
 * Upstream Handy drew "Handy" as hand-traced SVG paths. Those paths can't be
 * re-lettered, so the rebrand swaps them for an <svg><text> wordmark: same
 * component name, same props, same viewBox aspect ratio (930x328), so every
 * call site keeps working and the logo still scales with `width`/`height`.
 */
/** The product name. A brand, so it is not translated. */
const BRAND = "Jarvis";

const HandyTextLogo = ({
  width,
  height,
  className,
}: {
  width?: number;
  height?: number;
  className?: string;
}) => {
  return (
    <svg
      width={width}
      height={height}
      className={className}
      viewBox="0 0 930 328"
      fill="none"
      xmlns="http://www.w3.org/2000/svg"
      role="img"
      aria-label="Jarvis"
    >
      <text
        x="0"
        y="252"
        fill="#F9C5E8"
        fontSize="300"
        fontWeight="700"
        letterSpacing="-12"
        fontFamily="Georgia, 'Times New Roman', serif"
      >
        {BRAND}
      </text>
    </svg>
  );
};

export default HandyTextLogo;
