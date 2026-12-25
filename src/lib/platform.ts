/** The few things in the interface that differ between Windows and macOS. */

const userAgent = typeof navigator !== "undefined" ? navigator.userAgent.toLowerCase() : "";

export const IS_WINDOWS = userAgent.includes("windows");
export const IS_MAC = userAgent.includes("macintosh");

/** Main modifier key, as shown in texts. The handlers accept both Ctrl and ⌘. */
export const MOD_KEY = IS_MAC ? "⌘" : "Ctrl";

/** macOS keeps F11 for itself ("Show Desktop"). */
export const FULLSCREEN_KEY = IS_MAC ? "⌘+Shift+F" : "F11";

/**
 * Spotify's Web Playback SDK plays DRM audio. Edge WebView2 brings Widevine for that. The WebKit
 * view inside macOS apps does not have it, and the SDK was never tested there.
 */
export const WEB_SDK_SUPPORTED = !IS_MAC;
