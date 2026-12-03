export { AppearanceSettings } from "./ui/settings/AppearanceSettings";
export { BehaviorSettings } from "./ui/settings/BehaviorSettings";
export { GeneralSettings } from "./ui/settings/GeneralSettings";
export { PositionSettings } from "./ui/settings/PositionSettings";
export { ShellShortcutSection } from "./ui/settings/ShellShortcutSection";
export { useAppUpdate, type AppUpdateState } from "./hooks/useAppUpdate";
export { useIdleMemoryMode } from "./hooks/useIdleMemoryMode";
export { useLifecycle } from "./hooks/useLifecycle";
export { useNotchShell, type PlacementStatus } from "./hooks/useNotchShell";
export { usePanelResize, type ResizeEdge } from "./hooks/usePanelResize";
export type { AppUpdateViewModel, ShellViewModel } from "./model/view-model";
export {
  BACKGROUND_OPACITY_RANGE,
  defaults,
  PANEL_HEIGHT_RANGE,
  PANEL_WIDTH_RANGE,
  readPreferences,
  surfaceOpacityPercent,
  type BackgroundStyle,
  type CompactStyle,
  type Motion,
  type PanelPosition,
  type PanelSize,
  type Page,
  type Placement,
  type Preferences,
  type SettingsFocus,
  type SettingsTab,
} from "./model/preferences";
export { resolveSurface } from "./model/surface";
export { notchGutter, notchShape, SHOULDER_PX, type NotchShape } from "./model/placement";
export {
  cappedMorphDuration,
  isContentResize,
  morphDuration,
  morphMilliseconds,
  shouldAnimateNotch,
  updateMeasuredHeights,
  type NotchGeometry,
} from "./model/motion";
export { PanelResizeHandles } from "./ui/PanelResizeHandles";
export { ShellFrame } from "./ui/ShellFrame";
export {
  useNotchSurfaceSync,
  type HostSettleRequest,
  type SurfaceSize,
} from "./surface-sync/useNotchSurfaceSync";
export { SurfaceError } from "./ui/SurfaceError";
export type { RecoveryFrame } from "./surface-sync/useRenderedRegion";
