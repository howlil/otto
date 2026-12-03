import { useEffect, useState } from "react";
import type { StagedCapture } from "../../../platform/tauri";
import { IconButton, Text } from "../../../shared/ui";

export function ImagePreviewLightbox({
  item,
  loadFullImage,
  onClose,
}: {
  item: StagedCapture;
  loadFullImage?: (id: number) => Promise<string>;
  onClose: () => void;
}) {
  const [src, setSrc] = useState<string | null>(item.thumbnailDataUrl ?? null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    let active = true;
    setSrc(item.thumbnailDataUrl ?? null);
    setError(null);
    if (!loadFullImage) return;
    void loadFullImage(item.id)
      .then((url) => {
        if (active && url) setSrc(url);
      })
      .catch(() => {
        if (active && !item.thumbnailDataUrl) setError("Image preview is unavailable.");
      });
    return () => {
      active = false;
    };
  }, [item.id, item.thumbnailDataUrl, loadFullImage]);

  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key !== "Escape") return;
      event.preventDefault();
      event.stopPropagation();
      onClose();
    };
    document.addEventListener("keydown", onKeyDown, true);
    return () => document.removeEventListener("keydown", onKeyDown, true);
  }, [onClose]);

  return (
    <div
      role="dialog"
      aria-labelledby="otto-image-preview-title"
      className="mb-2 flex flex-col gap-1.5 rounded-otto-card border border-otto-line-strong bg-otto-surface p-2 shadow-lg"
    >
      <div className="flex items-center justify-between gap-2">
        <div className="min-w-0">
          <Text
            as="span"
            id="otto-image-preview-title"
            variant="status"
            className="block truncate text-otto-text-bright"
          >
            {item.label}
          </Text>
          <Text as="span" variant="caption" className="block truncate text-otto-text-tertiary">
            {item.preview}
          </Text>
        </div>
        <IconButton
          icon="close"
          size={13}
          label="Close image preview"
          variant="quiet"
          className="h-6 w-6 shrink-0 rounded-full"
          onClick={onClose}
        />
      </div>
      {src ? (
        <img
          src={src}
          alt={item.label}
          className="max-h-[210px] w-full rounded-otto-control border border-otto-line-soft bg-otto-ink-deep object-contain"
        />
      ) : (
        <Text as="p" variant="caption" className="m-0 py-4 text-center text-otto-text-tertiary">
          {error ?? "Loading preview…"}
        </Text>
      )}
    </div>
  );
}
