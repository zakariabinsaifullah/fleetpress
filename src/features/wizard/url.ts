const LOCAL_HOSTS = ["localhost", "127.0.0.1", "[::1]"];

/**
 * Whether the plugin connection would refuse this address: plain `http://` to somewhere
 * other than this computer. Mirrors `sites::url::is_insecure_remote`; the backend enforces it.
 */
export function needsHttpsForPlugin(url: string): boolean {
  try {
    const { protocol, hostname } = new URL(url);
    return protocol === "http:" && !LOCAL_HOSTS.includes(hostname) && !hostname.endsWith(".localhost");
  } catch {
    return false;
  }
}
