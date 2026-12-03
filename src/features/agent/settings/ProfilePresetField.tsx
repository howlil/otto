import { Text, TextField } from "../../../shared/ui";

export type ProfilePresetOption = {
  value: string;
  label: string;
  hint?: string;
};

export function ProfileTextField({
  id,
  label,
  value,
  maxLength,
  placeholder,
  onChange,
}: {
  id: string;
  label: string;
  value: string;
  maxLength: number;
  placeholder: string;
  onChange: (value: string) => void;
}) {
  return (
    <div className="min-w-0">
      <Text
        as="label"
        variant="caption"
        htmlFor={id}
        className="mb-1 block text-otto-text-tertiary"
      >
        {label}
      </Text>
      <TextField
        id={id}
        value={value}
        maxLength={maxLength}
        placeholder={placeholder}
        density="compact"
        onChange={(event) => onChange(event.target.value)}
      />
    </div>
  );
}

export function ProfilePresetField({
  id,
  label,
  value,
  maxLength,
  placeholder,
  presets,
  onChange,
}: {
  id: string;
  label: string;
  value: string;
  maxLength: number;
  placeholder: string;
  presets: readonly ProfilePresetOption[];
  onChange: (value: string) => void;
}) {
  const normalized = value.trim().toLowerCase();
  return (
    <div className="min-w-0 space-y-1.5">
      <Text as="label" variant="caption" htmlFor={id} className="block text-otto-text-tertiary">
        {label}
      </Text>
      <div className="flex flex-wrap gap-1.5">
        {presets.map((preset) => {
          const selected = normalized === preset.value.toLowerCase();
          return (
            <button
              key={preset.label}
              type="button"
              aria-pressed={selected}
              title={preset.hint}
              onClick={() => onChange(preset.value)}
              className={`inline-flex h-7 items-center rounded-otto-chip border px-2.5 text-otto-xs font-medium transition-colors duration-150 focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-otto-input-selected ${
                selected
                  ? "border-otto-line-focused bg-otto-selected text-otto-text"
                  : "border-otto-line-mid bg-otto-field-deep text-otto-text-secondary hover:border-otto-line-hover hover:bg-otto-control-hover hover:text-otto-text"
              }`}
            >
              {preset.label}
            </button>
          );
        })}
      </div>
      <TextField
        id={id}
        value={value}
        maxLength={maxLength}
        placeholder={placeholder}
        density="compact"
        onChange={(event) => onChange(event.target.value)}
      />
    </div>
  );
}
