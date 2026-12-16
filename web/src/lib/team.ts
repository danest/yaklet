export async function team<T>(
  workspace: string,
  endpoint: string,
  data: object,
): Promise<T> {
  const res = await fetch(
    "/api/workspaces/" + encodeURIComponent(workspace) + "/" + endpoint,
    {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(data),
    },
  );
  const value = await res.json().catch(() => null);
  if (!res.ok || value == null)
    throw Error((value as {error?:string}|null)?.error ?? "Could not reach your workspace.");
  return value as T;
}
