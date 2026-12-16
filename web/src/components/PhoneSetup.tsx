import { useEffect, useRef, useState } from "react";
import { QRCodeSVG } from "qrcode.react";
import { desktop } from "#/lib/desktop";

export function PhoneSetup() {
  const modal = useRef<HTMLDialogElement>(null);
  const [address, setAddress] = useState("");
  const [copied, setCopied] = useState(false);
  const [embedded, setEmbedded] = useState(false);
  useEffect(() => setEmbedded(desktop()), []);
  if (embedded) return null;
  return (
    <>
      <button
        className="h-9 cursor-pointer whitespace-nowrap font-medium hover:text-ink"
        type="button"
        onClick={() => {
          setAddress(location.origin);
          setCopied(false);
          modal.current?.showModal();
        }}
      >
        Connect phone
      </button>
      <dialog
        ref={modal}
        aria-labelledby="phone-title"
        className="m-auto w-[calc(100%-2rem)] max-w-sm rounded-xl bg-ground p-6 text-left text-ink shadow-xl backdrop:bg-black/40"
      >
        <div className="flex items-center justify-between gap-2">
          <h2 id="phone-title" className="text-base font-semibold">
            Connect your phone
          </h2>
          <form method="dialog">
            <button className="cursor-pointer px-1 text-sm text-ink-soft">
              Close
            </button>
          </form>
        </div>
        <p className="mt-2 text-sm text-ink-soft">
          Open Yaklet on your phone, choose <strong>Scan QR code</strong>, then
          confirm the address and sign in.
        </p>
        {address && (
          <QRCodeSVG
            title="Yaklet server address"
            value={address}
            size={200}
            level="M"
            marginSize={4}
            className="mx-auto my-4 rounded-lg"
          />
        )}
        <div className="flex items-center justify-between gap-3 rounded-lg bg-paper px-3 py-2 text-sm">
          <span className="break-all font-medium select-all">{address}</span>
          <button
            className="cursor-pointer font-medium text-ink-soft hover:text-ink"
            onClick={async () => {
              try {
                await navigator.clipboard.writeText(address);
                setCopied(true);
              } catch {
                const label = modal.current?.querySelector("span");
                if (label) window.getSelection()?.selectAllChildren(label);
              }
            }}
          >
            {copied ? "Copied" : "Copy"}
          </button>
        </div>
        <p className="mt-3 text-xs text-ink-soft">
          {address.startsWith("http:")
            ? "Local development only. A physical phone needs the deployed HTTPS address."
            : "The QR code only contains the server address. Your account stays private."}
        </p>
      </dialog>
    </>
  );
}
