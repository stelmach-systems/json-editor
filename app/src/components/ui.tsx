import { useModal } from "./useModal";
import type { ButtonHTMLAttributes, ReactNode } from "react";

interface ButtonProps extends ButtonHTMLAttributes<HTMLButtonElement> {
  icon?: ReactNode;
  variant?: "primary" | "ghost";
  /** Keyboard shortcut shown in the tooltip. */
  shortcut?: string;
}

/** Toolbar button. Colours come from the design tokens in index.css. */
export function Button({ icon, variant = "ghost", shortcut, children, title, className = "", ...rest }: ButtonProps) {
  const look =
    variant === "primary"
      ? "bg-accent text-white hover:brightness-110"
      : "text-text hover:bg-raised border border-transparent hover:border-border";
  const tip = title ?? (icon && typeof children === "string" ? children : undefined);
  return (
    <button
      type="button"
      data-tip={tip}
      data-shortcut={shortcut}
      aria-label={typeof children === "string" ? undefined : title}
      className={`inline-flex h-7 items-center gap-1.5 rounded-md px-2.5 text-[12px] font-medium transition-colors duration-150 disabled:cursor-default disabled:opacity-40 ${look} ${className}`}
      {...rest}
    >
      {icon}
      {children}
    </button>
  );
}

export function Divider() {
  return <span className="mx-1 h-4 w-px bg-border" aria-hidden />;
}

export interface ToastMessage {
  id: number;
  text: string;
  tone: "info" | "ok" | "danger";
}

export function Toast({ message }: { message: ToastMessage | null }) {
  if (!message) return null;
  const tone = { info: "text-text", ok: "text-ok", danger: "text-danger" }[message.tone];
  return (
    <div
      key={message.id}
      role="status"
      className={`toast pointer-events-none absolute z-50 bottom-10 left-1/2 -translate-x-1/2 rounded-lg border border-border bg-raised px-3 py-2 text-[12px] shadow-lg ${tone}`}
    >
      {message.text}
    </div>
  );
}

interface ConfirmProps {
  title: string;
  body: string;
  confirm: string;
  discard?: string;
  cancel: string;
  onConfirm: () => void;
  onDiscard?: () => void;
  onCancel: () => void;
}

/** Three-way question asked before unsaved work would be lost. */
export function ConfirmDialog({ title, body, confirm, discard, cancel, onConfirm, onDiscard, onCancel }: ConfirmProps) {
  const modal = useModal<HTMLDivElement>();
  return (
    <div
      className="fixed inset-0 z-40 flex items-center justify-center bg-black/25"
      onKeyDown={(e) => e.key === "Escape" && onCancel()}
    >
      <div ref={modal} tabIndex={-1} aria-modal="true" role="alertdialog" aria-label={title} className="w-[380px] rounded-xl border border-border bg-raised p-5 shadow-2xl">
        <div className="text-[14px] font-semibold">{title}</div>
        <div className="mt-1.5 text-muted">{body}</div>
        <div className="mt-5 flex justify-end gap-2">
          {discard && <Button onClick={onDiscard} className="mr-auto text-danger">
            {discard}
          </Button>}
          <Button onClick={onCancel} className="border-border">
            {cancel}
          </Button>
          <Button variant="primary" autoFocus onClick={onConfirm}>
            {confirm}
          </Button>
        </div>
      </div>
    </div>
  );
}
