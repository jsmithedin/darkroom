import * as React from "react"
import { cn } from "cn"

/** Wrap it around the text and the control: that ties the two together without ids. */
function Label({ className, ...props }: React.ComponentProps<"label">) {
  return (
    <label
      data-slot="label"
      className={cn(
        "flex min-w-0 flex-col gap-1.5 text-sm leading-snug text-muted-foreground",
        className
      )}
      {...props}
    />
  )
}

export { Label }
