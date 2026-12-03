import type { ReactNode } from "react";
import { Icon, type IconName } from "./Icon";
import { Text } from "./Text";

function Heading({ title, help, icon }: { title: string; help?: string; icon?: IconName }) {
  return (
    <span className="flex min-w-0 items-center gap-2.5">
      {icon && (
        <span className="flex size-4 shrink-0 items-center justify-center text-otto-text-tertiary">
          <Icon name={icon} size={15} />
        </span>
      )}
      <span className="min-w-0">
        <Text as="strong" variant="label" className="block text-otto-text-bright">
          {title}
        </Text>
        {help && (
          <Text as="small" variant="meta" className="mt-0.5 block text-otto-text-tertiary">
            {help}
          </Text>
        )}
      </span>
    </span>
  );
}

export function SettingRow({
  title,
  help,
  icon,
  htmlFor,
  titleHint,
  children,
}: {
  title: string;
  help?: string;
  icon?: IconName;
  htmlFor?: string;
  titleHint?: string;
  children: ReactNode;
}) {
  const Wrapper = htmlFor ? "label" : "div";
  return (
    <Wrapper
      htmlFor={htmlFor}
      title={titleHint}
      className={`flex min-h-9 items-center justify-between gap-3 py-1.5 ${htmlFor ? "cursor-pointer" : ""}`}
    >
      <Heading title={title} help={help} icon={icon} />
      <span className="flex shrink-0 items-center">{children}</span>
    </Wrapper>
  );
}

export function SettingGroup({ title, children }: { title?: string; children: ReactNode }) {
  return (
    <section className="min-w-0 space-y-0.5 pt-3 first:pt-0">
      {title && (
        <Text as="h3" variant="caption" className="mb-1.5 font-medium text-otto-text-tertiary">
          {title}
        </Text>
      )}
      {children}
    </section>
  );
}

export function SettingBlock({
  title,
  help,
  icon,
  action,
  htmlFor,
  children,
}: {
  title: string;
  help?: string;
  icon?: IconName;
  action?: ReactNode;
  htmlFor?: string;
  children: ReactNode;
}) {
  return (
    <section className="min-w-0">
      <div className={`${help ? "mb-1" : "mb-2"} flex min-h-7 items-center justify-between gap-2`}>
        <span className="flex min-w-0 items-center gap-2">
          {icon && (
            <span className="flex size-4 shrink-0 items-center justify-center text-otto-text-tertiary">
              <Icon name={icon} size={14} />
            </span>
          )}
          <Text
            as={htmlFor ? "label" : "span"}
            variant="label"
            htmlFor={htmlFor}
            className="text-otto-text-bright"
          >
            {title}
          </Text>
        </span>
        {action}
      </div>
      {help && (
        <Text as="small" variant="meta" className="mb-2 block text-otto-text-tertiary">
          {help}
        </Text>
      )}
      {children}
    </section>
  );
}

export function SettingsHeader({
  title,
  description,
  action,
}: {
  title: string;
  description?: string;
  action?: ReactNode;
}) {
  return (
    <div className="mb-3 flex items-start justify-between gap-3">
      <div className="min-w-0">
        <Text as="h2" variant="title" className="text-otto-text">
          {title}
        </Text>
        {description && (
          <Text as="p" variant="meta" className="mt-0.5 text-otto-text-tertiary">
            {description}
          </Text>
        )}
      </div>
      {action && <div className="shrink-0">{action}</div>}
    </div>
  );
}

export function SettingCard({
  title,
  help,
  icon,
  action,
  divided,
  children,
}: {
  title?: string;
  help?: string;
  icon?: IconName;
  action?: ReactNode;
  divided?: boolean;
  children: ReactNode;
}) {
  const hasHeader = Boolean(title || action || help);
  return (
    <section className="min-w-0 rounded-otto-card border border-otto-line-soft bg-otto-control/40 px-3 py-2.5">
      {hasHeader && (
        <div className="mb-2">
          <div className="flex min-h-6 items-center justify-between gap-2">
            <span className="flex min-w-0 items-center gap-2">
              {icon && (
                <span className="flex size-4 shrink-0 items-center justify-center text-otto-text-tertiary">
                  <Icon name={icon} size={14} />
                </span>
              )}
              {title && (
                <Text as="h3" variant="label" className="text-otto-text-bright">
                  {title}
                </Text>
              )}
            </span>
            {action && <span className="shrink-0">{action}</span>}
          </div>
          {help && (
            <Text as="p" variant="meta" className="mt-0.5 text-otto-text-tertiary">
              {help}
            </Text>
          )}
        </div>
      )}
      <div className={divided ? "divide-y divide-otto-line-soft/70" : ""}>{children}</div>
    </section>
  );
}
