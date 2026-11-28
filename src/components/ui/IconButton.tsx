import React from "react";

/**
 * A borderless icon-only button for row actions (copy, delete, summarise).
 *
 * `active` marks a toggled-on state — a saved entry, a summary that already
 * exists — by colouring the icon rather than changing its shape, so a row of
 * them stays even.
 */
export const IconButton: React.FC<{
  onClick: () => void;
  title: string;
  disabled?: boolean;
  active?: boolean;
  children: React.ReactNode;
}> = ({ onClick, title, disabled, active, children }) => (
  <button
    onClick={onClick}
    disabled={disabled}
    className={`p-1.5 rounded-md flex items-center justify-center transition-colors cursor-pointer disabled:cursor-not-allowed disabled:text-text/20 ${
      active
        ? "text-logo-primary hover:text-logo-primary"
        : "text-ink-3 hover:text-logo-primary"
    }`}
    title={title}
  >
    {children}
  </button>
);
