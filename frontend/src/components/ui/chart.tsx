import * as React from "react"
import { ResponsiveContainer, Tooltip, type TooltipContentProps } from "recharts"
import { cn } from "cn"

/**
 * shadcn's chart, less its `config`: that writes the colours into a `<style>` tag, which our
 * security policy blocks. Give each bar or line its `name` and a colour from the theme instead.
 * Give the axes their colour with `tick`: the class names shadcn styles have changed in Recharts.
 */
function ChartContainer({
  className,
  children,
  ...props
}: React.ComponentProps<"div"> & {
  children: React.ComponentProps<typeof ResponsiveContainer>["children"]
}) {
  return (
    <div
      data-slot="chart"
      className={cn(
        "text-[0.8125rem] [&_.recharts-surface]:outline-hidden",
        className
      )}
      {...props}
    >
      {/* The size to draw at until the real one is known */}
      <ResponsiveContainer initialDimension={{ width: 320, height: 200 }}>{children}</ResponsiveContainer>
    </div>
  )
}

const ChartTooltip = Tooltip

/** The figures come in the order the bars or lines are drawn, unless the caller sorts `payload`. */
function ChartTooltipContent({ active, payload, label }: TooltipContentProps) {
  if (!active || !payload.length) return null
  return (
    <div className="grid gap-1.5 rounded-lg border bg-popover px-2.5 py-2 text-popover-foreground shadow-xl">
      <div className="font-semibold">{label}</div>
      {payload.map((item) => (
        <div key={String(item.dataKey)} className="flex items-center gap-2">
          <span className="size-2.5 shrink-0 rounded-[2px]" style={{ backgroundColor: item.color }} />
          <span className="text-muted-foreground">{item.name}</span>
          <span className="ml-auto pl-3 font-semibold tabular-nums">{item.value}</span>
        </div>
      ))}
    </div>
  )
}

export { ChartContainer, ChartTooltip, ChartTooltipContent }
