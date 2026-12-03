import { useId, useRef, useState, type ChangeEvent } from "react";
import {
  Button,
  Icon,
  LOGO_EYE_STYLES,
  LOGO_SHAPES,
  OttoLogo,
  Range,
  StatusMessage,
  Text,
  Toggle,
  buildOttoLogoSvg,
  defaultLogoConfig,
  sanitizeCustomLogoSvg,
  useLogoConfig,
  type LogoConfig,
} from "../../../../shared/ui";
import { LogoPresetGrids } from "./LogoPresetGrids";
import { LogoStageHeader, type StageAction } from "./LogoStageHeader";

function downloadSvgFile(svg: string) {
  const url = URL.createObjectURL(new Blob([svg], { type: "image/svg+xml;charset=utf-8" }));
  Object.assign(document.createElement("a"), { href: url, download: "otto-logo.svg" }).click();
  URL.revokeObjectURL(url);
}

function describeSummary(config: LogoConfig): string {
  if (config.customSvg) return "Custom uploaded SVG";
  const shape = LOGO_SHAPES.find((item) => item.id === config.shape)?.label ?? config.shape;
  const eye = LOGO_EYE_STYLES.find((item) => item.id === config.eyeStyle)?.label ?? config.eyeStyle;
  return `${shape} · ${eye} eyes`;
}

function LogoExpandedBody(props: {
  panelId: string;
  config: LogoConfig;
  update: (patch: Partial<LogoConfig>) => void;
  onReset: () => void;
}) {
  const { panelId, config, update, onReset } = props;
  const [copied, setCopied] = useState(false);
  const [uploadError, setUploadError] = useState<string | null>(null);
  const fileRef = useRef<HTMLInputElement>(null);
  const set = (patch: Partial<LogoConfig>) => update({ ...patch, customSvg: null });
  const handleUpload = async (event: ChangeEvent<HTMLInputElement>) => {
    const file = event.target.files?.[0];
    event.target.value = "";
    if (!file) return;
    const clean = sanitizeCustomLogoSvg(await file.text());
    if (!clean) return setUploadError("Invalid SVG file. Choose a clean vector .svg under 48 KB.");
    setUploadError(null);
    update({ customSvg: clean });
  };
  const copySvg = () => {
    void navigator.clipboard?.writeText?.(buildOttoLogoSvg(config));
    setCopied(true);
    window.setTimeout(() => setCopied(false), 1600);
  };
  const extractSvg = () => downloadSvgFile(buildOttoLogoSvg(config));
  const actions: StageAction[] = [
    { key: "upload", icon: "upload", label: "Upload SVG", onClick: () => fileRef.current?.click() },
    ...(config.customSvg
      ? [{ key: "clear", icon: "delete" as const, label: "Clear SVG", onClick: () => set({}) }]
      : []),
    { key: "copy", icon: "copy", label: copied ? "Copied SVG" : "Copy SVG", onClick: copySvg },
    { key: "extract", icon: "download", label: "Extract SVG", onClick: extractSvg },
  ];
  return (
    <div id={panelId} className="space-y-3 border-t border-otto-line-soft px-3 py-3">
      <input
        ref={fileRef}
        type="file"
        accept=".svg,image/svg+xml"
        className="hidden"
        onChange={(event) => void handleUpload(event)}
      />
      <LogoStageHeader config={config} isCustom={false} actions={actions} onReset={onReset} />
      {uploadError && <StatusMessage tone="error">{uploadError}</StatusMessage>}
      <LogoPresetGrids config={config} update={update} />
      <Range
        icon="assistant"
        label="Eye size"
        value={config.eyeScale}
        min={75}
        max={130}
        unit="%"
        onChange={(eyeScale) => set({ eyeScale })}
      />
      <Range
        icon="move"
        label="Eye spacing"
        value={config.eyeGap}
        min={4}
        max={14}
        unit=" px"
        onChange={(eyeGap) => set({ eyeGap })}
      />
      <Toggle
        icon="zap"
        title="Eye glow"
        checked={config.glow}
        onChange={(glow) => set({ glow })}
      />
    </div>
  );
}

export function LogoCustomizer() {
  const [config, update, reset] = useLogoConfig();
  const [expanded, setExpanded] = useState(false);
  const panelId = useId();
  const isCustom = JSON.stringify(config) !== JSON.stringify(defaultLogoConfig);
  const toggle = () => setExpanded((current) => !current);
  return (
    <section className="min-w-0 rounded-otto-card border border-otto-line-soft bg-otto-control/40">
      <div className="flex items-center justify-between gap-2.5 px-3 py-2.5">
        <button
          type="button"
          onClick={toggle}
          className="flex min-w-0 flex-1 items-center gap-2.5 rounded-otto-chip text-left focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-otto-input-selected"
        >
          <OttoLogo compact config={config} expressive />
          <span className="min-w-0">
            <Text as="span" variant="label" className="block truncate text-otto-text-bright">
              Notch logo
            </Text>
            <Text as="span" variant="meta" className="block truncate text-otto-text-tertiary">
              {describeSummary(config)}
            </Text>
          </span>
        </button>
        <div className="flex shrink-0 items-center gap-1.5">
          {isCustom && (
            <Button
              variant="quiet"
              size="xs"
              icon="reset"
              onClick={(event) => {
                event.stopPropagation();
                reset();
              }}
            >
              Reset logo
            </Button>
          )}
          <Button
            variant="secondary"
            size="xs"
            aria-expanded={expanded}
            aria-controls={panelId}
            onClick={toggle}
          >
            {expanded ? "Done" : "Customize"}
            <Icon name={expanded ? "chevronUp" : "chevronDown"} size={13} />
          </Button>
        </div>
      </div>
      {expanded && (
        <LogoExpandedBody panelId={panelId} config={config} update={update} onReset={reset} />
      )}
    </section>
  );
}
