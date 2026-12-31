import { Button as ButtonPrimitive } from "@base-ui/react/button"
import { cva, type VariantProps } from "class-variance-authority"
import { cn } from "cn"

/** Also for links that look like buttons: `<Link className={buttonVariants({ variant: "secondary" })}>`. */
const buttonVariants = cva(
  "inline-flex cursor-pointer items-center justify-center gap-2 border border-transparent bg-clip-padding leading-tight font-semibold no-underline transition-colors outline-none select-none focus-visible:border-ring focus-visible:ring-3 focus-visible:ring-ring/50 disabled:pointer-events-none disabled:opacity-45 [&_svg]:pointer-events-none [&_svg]:shrink-0 [&_svg:not([class*='size-'])]:size-4",
  {
    variants: {
      variant: {
        default: "bg-primary font-bold text-primary-foreground hover:bg-white",
        secondary: "bg-secondary text-secondary-foreground hover:bg-accent",
        ghost: "text-muted-foreground hover:text-foreground",
        destructive: "bg-secondary text-destructive hover:bg-accent",
        link: "text-foreground underline underline-offset-3",
      },
      size: {
        default: "min-h-touch rounded-full px-4 text-[0.95rem]",
        /** The one thing a form is for. */
        lg: "min-h-touch-lg rounded-xl px-5.5 text-[1.0625rem]",
        icon: "size-touch min-h-touch rounded-full",
      },
    },
    compoundVariants: [{ variant: ["ghost", "link"], size: "default", className: "px-2.5" }],
    defaultVariants: {
      variant: "default",
      size: "default",
    },
  }
)

function Button({
  className,
  variant = "default",
  size = "default",
  ...props
}: ButtonPrimitive.Props & VariantProps<typeof buttonVariants>) {
  return (
    <ButtonPrimitive
      data-slot="button"
      className={cn(buttonVariants({ variant, size, className }))}
      {...props}
    />
  )
}

export { Button, buttonVariants }
