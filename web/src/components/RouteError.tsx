import { useRouter } from "@tanstack/react-router";
import type { ErrorComponentProps } from "@tanstack/react-router";
import { useState } from "react";
import { Button, Card, Page } from "#/components/ui";
import { SOMETHING_WRONG, UNREACHABLE } from "#/lib/messages";

/**
 * Shown in place of a page that couldn't load. Usually the API is down or
 * mid-deploy, so it offers to try again and leaves the session alone.
 */
export function RouteError({ error }: ErrorComponentProps) {
  const router = useRouter();
  const [busy, setBusy] = useState(false);
  const unreachable = error instanceof Error && error.message === UNREACHABLE;

  async function retry() {
    setBusy(true);
    try {
      // Loads the page again, starting with who is signed in.
      await router.invalidate();
    } finally {
      setBusy(false);
    }
  }

  return (
    <Page centered>
      <Card className="mx-auto max-w-sm">
        <p role="alert" className="text-[15px] font-semibold">
          {unreachable ? UNREACHABLE : SOMETHING_WRONG}
        </p>
        <Button busy={busy} onClick={retry} className="mt-4 w-full">
          Try again
        </Button>
      </Card>
    </Page>
  );
}
