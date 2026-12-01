/**
 * The operating system as the WebView reports it. The page has no native call to ask the OS, so this is all it can read: the user
 * agent, and the user-agent data when the WebView offers it (that is what tells Windows 11 from Windows 10). The build number is
 * not available. Used by "Sao chép thông tin" in Settings › Giới thiệu, which says "Không đọc được" when this gives null.
 */
type UserAgentData = {
  platform?: string;
  getHighEntropyValues?(hints: string[]): Promise<{ platformVersion?: string; architecture?: string; bitness?: string }>;
};
export type WebViewIdentity = { userAgent: string; userAgentData?: UserAgentData };

function architecture(ua: string, kind?: string, bitness?: string): string {
  if (kind === "arm") return bitness === "32" ? "arm" : "arm64";
  if (kind === "x86") return bitness === "32" ? "x86" : "x64";
  if (/arm64|aarch64/i.test(ua)) return "arm64";
  if (/Win64|WOW64|x86_64|x64|amd64/i.test(ua)) return "x64";
  return /\b(?:i[3-6]86|x86)\b/i.test(ua) ? "x86" : "";
}

export async function describeOs(web: WebViewIdentity = navigator as unknown as WebViewIdentity): Promise<string | null> {
  const ua = web.userAgent ?? "";
  const family = web.userAgentData?.platform
    || (/Windows/.test(ua) ? "Windows" : /Macintosh|Mac OS X/.test(ua) ? "macOS" : /Linux|X11/.test(ua) ? "Linux" : "");
  if (!family) return null;
  let name = family, arch = architecture(ua);
  if (/^windows/i.test(family)) {
    name = /Windows NT \d+\.\d+/.exec(ua)?.[0] ?? "Windows";
    try {
      const high = await web.userAgentData?.getHighEntropyValues?.(["platformVersion", "architecture", "bitness"]);
      const major = Number.parseInt(high?.platformVersion ?? "", 10);
      if (major >= 13) name = "Windows 11";
      else if (major >= 1) name = "Windows 10";
      arch = architecture(ua, high?.architecture, high?.bitness) || arch;
    } catch { /* the WebView may refuse the details; the user agent still says what it can */ }
  }
  return arch ? `${name} (${arch})` : name;
}
