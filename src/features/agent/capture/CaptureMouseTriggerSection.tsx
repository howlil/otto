import type { CaptureMouseTrigger } from "../../../platform/tauri";
import { ActiveIndicatorGroup, Icon, Text, type IconName } from "../../../shared/ui";
import { IMAGE_REASON } from "./CaptureSourceSection";

const MOUSE_TRIGGER_CHOICES: ReadonlyArray<{
  value: CaptureMouseTrigger;
  label: string;
  icon: IconName;
  hint: string;
  needsImage: boolean;
}> = [
  {
    value: "off",
    label: "Off",
    icon: "ban",
    hint: "Use keyboard shortcuts or the camera button only",
    needsImage: false,
  },
  {
    value: "tripleLeft",
    label: "Triple left-click",
    icon: "behavior",
    hint: "Triple-click to drag an area, or tap to arm",
    needsImage: true,
  },
  {
    value: "middleClick",
    label: "Middle-click",
    icon: "mouse",
    hint: "Middle-click and drag an area, or tap to arm",
    needsImage: true,
  },
  {
    value: "sideButton",
    label: "Side button",
    icon: "arrowLeftRight",
    hint: "Mouse side button to drag an area, or tap to arm",
    needsImage: true,
  },
];

export function CaptureMouseTriggerPicker({
  value,
  imageTransport,
  disabled,
  onChange,
}: {
  value: CaptureMouseTrigger;
  imageTransport: boolean;
  disabled: boolean;
  onChange: (next: CaptureMouseTrigger) => void;
}) {
  return (
    <ActiveIndicatorGroup
      activeKey={value}
      className="grid grid-cols-2 gap-2"
      indicatorClassName="rounded-otto-card border border-otto-line-focused bg-otto-selected"
    >
      {MOUSE_TRIGGER_CHOICES.map((option) => {
        const selected = value === option.value;
        const gated = option.needsImage && !imageTransport;
        return (
          <button
            key={option.value}
            type="button"
            aria-pressed={selected}
            disabled={disabled || gated}
            title={gated ? IMAGE_REASON : option.hint}
            data-active-key={option.value}
            onClick={() => onChange(option.value)}
            className={[
              "relative z-[1] flex h-11 min-w-0 items-center gap-2.5 rounded-otto-card border px-2.5 text-left transition-[background,border-color] duration-[var(--otto-selection-duration)] ease-otto focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-otto-input-selected disabled:opacity-45",
              selected
                ? "border-transparent bg-transparent text-otto-text"
                : "border-otto-line bg-otto-control text-otto-text-secondary hover:border-otto-line-hover hover:bg-otto-control-hover hover:text-otto-text",
            ].join(" ")}
          >
            <span
              className={`flex size-7 shrink-0 items-center justify-center rounded-otto-control ${
                selected
                  ? "bg-otto-raised-deep text-otto-text"
                  : "bg-otto-ink-deep text-otto-text-tertiary"
              }`}
            >
              <Icon name={option.icon} size={15} />
            </span>
            <Text as="span" variant="label" className="min-w-0 flex-1 truncate">
              {option.label}
            </Text>
            {selected && (
              <span className="flex size-4 shrink-0 items-center justify-center rounded-full bg-otto-invert-bg text-otto-invert-text">
                <Icon name="check" size={10} />
              </span>
            )}
          </button>
        );
      })}
    </ActiveIndicatorGroup>
  );
}
