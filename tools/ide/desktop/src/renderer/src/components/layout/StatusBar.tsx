import {
  AlertCircle,
  CheckCircle2,
  Circle,
  Code2,
  Cpu,
  GitBranch,
  HardDrive,
  Loader2,
  Map,
  Radio,
  Save,
  TriangleAlert,
} from "lucide-react";

export type StatusTone = "neutral" | "success" | "warning" | "danger" | "running";

export type StatusBarItem = {
  id: string;
  label: string;
  title?: string;
  tone?: StatusTone;
  icon?: "git" | "problems" | "lsp" | "index" | "task" | "language" | "cursor" | "save" | "resource";
  priority?: "primary" | "secondary" | "optional";
  onClick?: () => void;
};

type StatusBarProps = {
  leftItems: StatusBarItem[];
  rightItems: StatusBarItem[];
};

export function StatusBar({ leftItems, rightItems }: StatusBarProps) {
  return (
    <footer className="statusbar-v3" aria-label="IDE status">
      <div className="statusbar-v3__group statusbar-v3__group--left">
        {leftItems.map((item) => (
          <StatusItem key={item.id} item={item} />
        ))}
      </div>
      <div className="statusbar-v3__group statusbar-v3__group--right">
        {rightItems.map((item) => (
          <StatusItem key={item.id} item={item} />
        ))}
      </div>
    </footer>
  );
}

function StatusItem({ item }: { item: StatusBarItem }) {
  const className = [
    "statusbar-v3__item",
    `statusbar-v3__item--${item.tone ?? "neutral"}`,
    item.priority === "optional" ? "statusbar-v3__item--optional" : "",
    item.priority === "secondary" ? "statusbar-v3__item--secondary" : "",
  ].filter(Boolean).join(" ");
  const content = (
    <>
      {item.icon ? <StatusIcon icon={item.icon} tone={item.tone} /> : null}
      <span>{item.label}</span>
    </>
  );

  if (item.onClick) {
    return (
      <button
        type="button"
        className={className}
        title={item.title ?? item.label}
        aria-label={item.title ?? item.label}
        onClick={item.onClick}
      >
        {content}
      </button>
    );
  }

  return (
    <span className={className} title={item.title ?? item.label}>
      {content}
    </span>
  );
}

function StatusIcon({
  icon,
  tone,
}: {
  icon: NonNullable<StatusBarItem["icon"]>;
  tone?: StatusTone;
}) {
  const size = 13;
  const strokeWidth = 2;
  if (tone === "running") {
    return <Loader2 size={size} strokeWidth={strokeWidth} aria-hidden="true" />;
  }
  if (tone === "danger") {
    return <AlertCircle size={size} strokeWidth={strokeWidth} aria-hidden="true" />;
  }
  if (tone === "success") {
    return <CheckCircle2 size={size} strokeWidth={strokeWidth} aria-hidden="true" />;
  }

  switch (icon) {
    case "git":
      return <GitBranch size={size} strokeWidth={strokeWidth} aria-hidden="true" />;
    case "problems":
      return <TriangleAlert size={size} strokeWidth={strokeWidth} aria-hidden="true" />;
    case "lsp":
      return <Radio size={size} strokeWidth={strokeWidth} aria-hidden="true" />;
    case "index":
      return <HardDrive size={size} strokeWidth={strokeWidth} aria-hidden="true" />;
    case "task":
      return <Circle size={size} strokeWidth={strokeWidth} aria-hidden="true" />;
    case "language":
      return <Code2 size={size} strokeWidth={strokeWidth} aria-hidden="true" />;
    case "cursor":
      return <Map size={size} strokeWidth={strokeWidth} aria-hidden="true" />;
    case "save":
      return <Save size={size} strokeWidth={strokeWidth} aria-hidden="true" />;
    case "resource":
      return <Cpu size={size} strokeWidth={strokeWidth} aria-hidden="true" />;
    default:
      return null;
  }
}
