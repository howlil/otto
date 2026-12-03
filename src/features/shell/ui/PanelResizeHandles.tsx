import type { PointerEvent } from "react";
import type { HostAnchor } from "../../../platform/tauri/shell";
import { VisuallyHidden } from "../../../shared/ui";
import type { ResizeEdge } from "../hooks/usePanelResize";

type HandleSpec = {
  edge: ResizeEdge;
  className: string;
  corner?: boolean;
};

function handlesForAnchor(anchor: HostAnchor): HandleSpec[] {
  const topAnchored = anchor.vertical !== "bottom";
  const list: HandleSpec[] = [
    { edge: "w", className: "left-0 top-3 bottom-3 w-1.5 cursor-ew-resize" },
    { edge: "e", className: "right-0 top-3 bottom-3 w-1.5 cursor-ew-resize" },
  ];
  if (topAnchored) {
    list.push(
      { edge: "s", className: "bottom-0 left-3 right-3 h-1.5 cursor-ns-resize" },
      { edge: "sw", className: "bottom-0 left-0 h-3.5 w-3.5 cursor-nesw-resize" },
      { edge: "se", className: "bottom-0 right-0 h-3.5 w-3.5 cursor-nwse-resize", corner: true },
    );
  } else {
    list.push(
      { edge: "n", className: "top-0 left-3 right-3 h-1.5 cursor-ns-resize" },
      { edge: "nw", className: "top-0 left-0 h-3.5 w-3.5 cursor-nwse-resize" },
      { edge: "ne", className: "top-0 right-0 h-3.5 w-3.5 cursor-nesw-resize" },
    );
  }
  return list;
}

export function PanelResizeHandles({
  expanded,
  anchor = { horizontal: "center", vertical: "top" },
  onStartResize,
  onResetSize,
}: {
  expanded: boolean;
  anchor?: HostAnchor;
  onStartResize?: (edge: ResizeEdge, event: PointerEvent<HTMLElement>) => void;
  onResetSize?: () => void;
}) {
  if (!expanded || !onStartResize) return null;
  const handles = handlesForAnchor(anchor);

  return (
    <>
      {handles.map(({ edge, className, corner }) => (
        <button
          key={edge}
          type="button"
          tabIndex={-1}
          data-otto-resize-handle={edge}
          title="Drag to resize · Double-click to reset size"
          className={`group absolute z-30 select-none touch-none border-0 bg-transparent p-0 outline-none ${className}`}
          onPointerDown={(event) => onStartResize(edge, event)}
          onDoubleClick={(event) => {
            event.stopPropagation();
            onResetSize?.();
          }}
        >
          <VisuallyHidden>Resize panel</VisuallyHidden>
          {corner && (
            <span
              aria-hidden="true"
              className="pointer-events-none absolute bottom-1.5 right-1.5 h-2 w-2 rounded-br-[3px] border-b border-r border-otto-line-strong/45 transition-colors duration-150 group-hover:border-otto-text-secondary"
            />
          )}
        </button>
      ))}
    </>
  );
}
