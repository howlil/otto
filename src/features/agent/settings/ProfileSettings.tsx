import { useState } from "react";
import type { AssistantProfile } from "../../../platform/tauri";
import { Button, SettingCard, Text, TextArea } from "../../../shared/ui";
import {
  MAX_PROFILE_FIELD_LENGTH,
  MAX_PROFILE_FOCUS_LENGTH,
  MAX_PROFILE_INSTRUCTIONS_LENGTH,
  MAX_PROFILE_NAME_LENGTH,
  MAX_PROFILE_ROLE_LENGTH,
  emptyAssistantProfile,
  hasAssistantProfile,
} from "../model/assistant-profile";
import { ONBOARDING_LANGUAGES, ONBOARDING_STYLES } from "../model/onboarding-presets";
import { ProfilePresetField, ProfileTextField } from "./ProfilePresetField";

function ProfileHeaderActions({
  filled,
  confirmClear,
  onStartOnboarding,
  onRequestClear,
  onConfirmClear,
  onCancelClear,
}: {
  filled: boolean;
  confirmClear: boolean;
  onStartOnboarding?: () => void;
  onRequestClear: () => void;
  onConfirmClear: () => void;
  onCancelClear: () => void;
}) {
  if (confirmClear && filled) {
    return (
      <div className="flex items-center gap-1.5">
        <Text as="span" variant="meta" className="text-otto-text-secondary">
          Clear?
        </Text>
        <Button variant="primary" size="link" onClick={onConfirmClear}>
          Confirm
        </Button>
        <Button variant="quiet" size="link" onClick={onCancelClear}>
          Cancel
        </Button>
      </div>
    );
  }
  return (
    <div className="flex items-center gap-1">
      {onStartOnboarding && (
        <Button variant="quiet" size="link" icon="assistant" onClick={onStartOnboarding}>
          Setup guide
        </Button>
      )}
      {filled && (
        <Button variant="quiet" size="link" icon="delete" onClick={onRequestClear}>
          Clear
        </Button>
      )}
    </div>
  );
}

export function ProfileSettings({
  profile = emptyAssistantProfile,
  onChange,
  onClear,
  onStartOnboarding,
}: {
  profile?: AssistantProfile;
  onChange?: (next: AssistantProfile) => void;
  onClear?: () => void;
  onStartOnboarding?: () => void;
}) {
  const [confirmClear, setConfirmClear] = useState(false);
  const filled = hasAssistantProfile(profile);
  const update = (patch: Partial<AssistantProfile>) => onChange?.({ ...profile, ...patch });

  return (
    <div className="space-y-3">
      <SettingCard
        title="About you"
        icon="user"
        help="Helps Otto tailor explanations to your background."
        action={
          <ProfileHeaderActions
            filled={filled}
            confirmClear={confirmClear}
            onStartOnboarding={onStartOnboarding}
            onRequestClear={() => setConfirmClear(true)}
            onConfirmClear={() => {
              setConfirmClear(false);
              onClear?.();
            }}
            onCancelClear={() => setConfirmClear(false)}
          />
        }
      >
        <div className="space-y-2.5">
          <div className="grid min-w-0 grid-cols-2 gap-2">
            <ProfileTextField
              id="otto-profile-name"
              label="Name"
              value={profile.name}
              maxLength={MAX_PROFILE_NAME_LENGTH}
              placeholder="What should Otto call you?"
              onChange={(name) => update({ name })}
            />
            <ProfileTextField
              id="otto-profile-role"
              label="Role"
              value={profile.role}
              maxLength={MAX_PROFILE_ROLE_LENGTH}
              placeholder="Student, Developer, Designer…"
              onChange={(role) => update({ role })}
            />
          </div>
          <ProfileTextField
            id="otto-profile-focus"
            label="Focus & interests"
            value={profile.focus}
            maxLength={MAX_PROFILE_FOCUS_LENGTH}
            placeholder="Topics, subjects, or goals…"
            onChange={(focus) => update({ focus })}
          />
        </div>
      </SettingCard>

      <SettingCard
        title="How Otto answers"
        icon="assistant"
        help="Pick a quick preset or type your own preference."
      >
        <div className="space-y-3">
          <ProfilePresetField
            id="otto-profile-language"
            label="Answer language"
            value={profile.language}
            maxLength={MAX_PROFILE_FIELD_LENGTH}
            placeholder="Auto, Indonesian, English…"
            presets={ONBOARDING_LANGUAGES}
            onChange={(language) => update({ language })}
          />
          <ProfilePresetField
            id="otto-profile-level"
            label="Level & tone"
            value={profile.level}
            maxLength={MAX_PROFILE_FIELD_LENGTH}
            placeholder="Concise & direct, Warm & guided…"
            presets={ONBOARDING_STYLES}
            onChange={(level) => update({ level })}
          />
          <div className="min-w-0">
            <Text
              as="label"
              variant="caption"
              htmlFor="otto-profile-instructions"
              className="mb-1 block text-otto-text-tertiary"
            >
              Instructions
            </Text>
            <TextArea
              id="otto-profile-instructions"
              rows={3}
              value={profile.instructions}
              maxLength={MAX_PROFILE_INSTRUCTIONS_LENGTH}
              placeholder="Preferred style, topics, or analogies…"
              className="block w-full resize-none rounded-otto-control border border-otto-line-mid bg-otto-field-deep px-2.5 py-2 text-otto-sm leading-[1.45] text-otto-text-bright outline-none placeholder:text-otto-text-subtle focus:border-otto-line-focused"
              onChange={(event) => update({ instructions: event.target.value })}
            />
          </div>
        </div>
      </SettingCard>
    </div>
  );
}
