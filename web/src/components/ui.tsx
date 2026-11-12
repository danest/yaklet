import type {
  ButtonHTMLAttributes,
  InputHTMLAttributes,
  ReactNode,
} from "react";

/** The narrow column the signed-in pages sit in. */
export function Page({
  children,
  centered = false,
}: {
  children: ReactNode;
  /** Sit a single card lower on the page, as on sign-in. */
  centered?: boolean;
}) {
  return (
    <div
      className={`mx-auto w-full max-w-xl px-4 pb-10 ${centered ? "pt-8 sm:pt-20" : "pt-5"}`}
    >
      {children}
    </div>
  );
}

export function Card({
  children,
  className = "",
}: {
  children: ReactNode;
  className?: string;
}) {
  return (
    <section className={`raised rounded-xl bg-paper p-4 ${className}`}>
      {children}
    </section>
  );
}

type ButtonProps = ButtonHTMLAttributes<HTMLButtonElement> & {
  variant?: "primary" | "plain" | "quiet";
  busy?: boolean;
};

export function Button({
  variant = "primary",
  busy = false,
  disabled,
  className = "",
  children,
  ...rest
}: ButtonProps) {
  const look = {
    primary: "pressable min-h-10 px-4 bg-blue text-white hover:bg-blue-deep",
    plain: "pressable min-h-10 px-4 bg-blue-wash text-ink hover:bg-blue-tint",
    // Text-only: at least 24px tall so it stays easy to hit.
    quiet:
      "min-h-6 text-blue underline-offset-4 hover:text-blue-deep hover:underline",
  }[variant];
  return (
    <button
      {...rest}
      disabled={disabled || busy}
      className={`inline-flex cursor-pointer items-center justify-center rounded-lg font-semibold disabled:cursor-not-allowed disabled:opacity-60 ${look} ${className}`}
    >
      {busy ? "One sec…" : children}
    </button>
  );
}

type FieldProps = InputHTMLAttributes<HTMLInputElement> & {
  label: string;
  /** Hides the label visually while keeping it for screen readers. */
  quietLabel?: boolean;
};

export function Field({
  label,
  quietLabel,
  className = "",
  ...rest
}: FieldProps) {
  return (
    <label className="block w-full">
      <span
        className={
          quietLabel ? "sr-only" : "mb-1 block text-[13px] font-semibold"
        }
      >
        {label}
      </span>
      <input
        {...rest}
        className={`min-h-10 w-full rounded-lg border border-field bg-paper px-3 text-base placeholder:text-ink-soft ${className}`}
      />
    </label>
  );
}

/** A problem to fix, shown next to the form that caused it. */
export function Problem({ children }: { children: ReactNode }) {
  if (!children) return null;
  return (
    <p
      role="alert"
      className="mt-2 rounded-lg bg-coral-wash px-3 py-2 text-sm font-medium text-coral"
    >
      {children}
    </p>
  );
}

/** A round badge with someone's initial. */
export function Initial({ name }: { name: string }) {
  return (
    <span
      aria-hidden
      className="grid size-8 shrink-0 place-items-center rounded-full bg-blue-wash text-sm font-bold uppercase text-blue-deep"
    >
      {name.trim().charAt(0) || "?"}
    </span>
  );
}
