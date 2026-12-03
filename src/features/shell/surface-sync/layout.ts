import type { NotchHost, NotchSurface } from "../../../platform/tauri";
import { SHOULDER_PX, type NotchShape } from "../model/placement";
import { PANEL_HEIGHT_RANGE, PANEL_WIDTH_RANGE, type PanelSize } from "../model/preferences";

export type SurfaceSize = { width: number; height: number };
export const HOST_CAPACITY: SurfaceSize = { width: 550, height: 610 };
const fallbackLayouts = {
  agentCompact: [228, 40],
  agentCompactCircle: [40, 40],
  agentReady: [526, 170],
  agentThinking: [526, 236],
  agentFull: [526, 346],
  agentError: [526, 270],
  settings: [526, 420],
} satisfies Record<NotchSurface, readonly [number, number]>;

function isCompactSurface(surface: NotchSurface): boolean {
  return surface === "agentCompact" || surface === "agentCompactCircle";
}

export function hostCapacityFor(
  panelSize: PanelSize | null | undefined,
  resizing = false,
): SurfaceSize {
  if (resizing) {
    return {
      width: Math.max(HOST_CAPACITY.width, PANEL_WIDTH_RANGE[1] + 2 * SHOULDER_PX),
      height: Math.max(HOST_CAPACITY.height, PANEL_HEIGHT_RANGE[1]),
    };
  }
  if (!panelSize || (panelSize.width == null && panelSize.height == null)) {
    return HOST_CAPACITY;
  }
  return {
    width: Math.max(HOST_CAPACITY.width, (panelSize.width ?? 0) + 2 * SHOULDER_PX),
    height: Math.max(HOST_CAPACITY.height, panelSize.height ?? 0),
  };
}

function resolveHeight(
  surface: NotchSurface,
  baseHeight: number,
  contentHeight: number | undefined,
  contentTop: number,
  customHeight: number | null | undefined,
): number {
  if (isCompactSurface(surface)) return baseHeight;
  const minimum = surface.startsWith("agent") ? 170 : 1;
  if (customHeight != null) return Math.max(minimum, customHeight) + contentTop;
  if (contentHeight !== undefined && Number.isFinite(contentHeight)) {
    return Math.max(minimum, contentHeight) + contentTop;
  }
  return baseHeight;
}

export function surfaceLayout(
  surface: NotchSurface,
  shape: NotchShape,
  contentHeight: number | undefined,
  host: Pick<NotchHost, "width" | "height" | "layouts" | "scale" | "contentTop"> | null,
  panelSize?: PanelSize | null,
): SurfaceSize {
  const [baseWidth, baseHeight] = host?.layouts[surface] ?? fallbackLayouts[surface];
  const width =
    !isCompactSurface(surface) && panelSize?.width != null ? panelSize.width : baseWidth;
  const height = resolveHeight(
    surface,
    baseHeight,
    contentHeight,
    host?.contentTop ?? 0,
    panelSize?.height,
  );
  const bounds = host ?? hostCapacityFor(panelSize);
  const scale = host?.scale ?? 1;
  const maxWidth = bounds.width - (shape === "attached" ? 2 * SHOULDER_PX : 0);
  return {
    width: Math.max(1, Math.min(Math.round(width * scale), Math.floor(maxWidth * scale))) / scale,
    height: Math.max(1, Math.min(Math.round(height * scale) / scale, bounds.height)),
  };
}
