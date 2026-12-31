import { Link } from "react-router-dom";
import { Alert } from "@/components/ui/alert";
import { buttonVariants } from "@/components/ui/button";
import { insufficientStock } from "../api/stock";

/** An error from a write. A refused stock write also offers to record a purchase or a recount. */
export function ErrorNote({ error }: { error: unknown }) {
  if (!error) return null;
  const message = error instanceof Error ? error.message : "Something went wrong.";
  const short = insufficientStock(error);
  return (
    <Alert variant="destructive">
      <p>{message}</p>
      {short && (
        <div className="mt-2 flex flex-wrap gap-2">
          <Link
            className={buttonVariants({ variant: "secondary" })}
            to={`/stock?recount=${short.film_id}:${short.format_id}`}
          >
            Record a recount
          </Link>
          <Link
            className={buttonVariants({ variant: "secondary" })}
            to={`/purchases?film=${short.film_id}&format=${short.format_id}`}
          >
            Record a purchase
          </Link>
        </div>
      )}
    </Alert>
  );
}
