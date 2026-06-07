import { cn } from "@seedr/ui/lib/utils";
import * as React from "react";

function Progress({
  value = 0,
  max = 100,
  className,
  ...props
}: Omit<React.ComponentProps<"div">, "children"> & {
  value?: number;
  max?: number;
}) {
  const pct = max <= 0 ? 0 : Math.min(100, Math.max(0, (value / max) * 100));
  return (
    <div
      role="progressbar"
      aria-valuenow={value}
      aria-valuemin={0}
      aria-valuemax={max}
      data-slot="progress"
      className={cn(
        "relative h-1.5 w-full overflow-hidden rounded-none bg-muted",
        className,
      )}
      {...props}
    >
      <div
        data-slot="progress-indicator"
        style={{ width: `${pct}%` }}
        className="h-full bg-primary transition-[width] duration-300 ease-out"
      />
    </div>
  );
}

export { Progress };
