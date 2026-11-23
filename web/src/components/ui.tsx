import { useState } from "react";
import type {
  ButtonHTMLAttributes,
  InputHTMLAttributes,
  ReactNode,
  Ref,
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
  /** Passed on to the button, as React 19 passes refs. */
  ref?: Ref<HTMLButtonElement>;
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

/** Something to send, such as a link, under what it's for, with a button
 * that copies it. Its `data-` attributes go on the box. */
export function CopyBox({
  heading,
  text,
  ...data
}: {
  heading: ReactNode;
  text: string;
  [attribute: `data-${string}`]: boolean | string | undefined;
}) {
  // Which text was copied, so a new one starts uncopied.
  const [copied, setCopied] = useState<string | null>(null);
  return (
    <div className="rounded-lg bg-mint-wash p-3 text-sm" {...data}>
      <p className="font-semibold">{heading}</p>
      <div className="mt-1.5 flex flex-wrap items-center gap-2">
        <code className="min-w-0 flex-1 rounded bg-paper px-2 py-1 font-mono text-[12px] break-all">
          {text}
        </code>
        <Button
          type="button"
          variant="plain"
          onClick={() =>
            void navigator.clipboard
              .writeText(text)
              .then(() => setCopied(text))
              .catch(() => setCopied(null))
          }
        >
          {copied === text ? "Copied" : "Copy"}
        </Button>
      </div>
    </div>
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
