import { useEffect, useRef } from "react";

/**
 * Moves keyboard and screen-reader focus to the new step's heading when a wizard step
 * changes, so the user is not left on a button that no longer exists. Not on first show.
 */
export function useStepFocus<T extends HTMLElement>(step: string) {
  const container = useRef<T>(null);
  const first = useRef(true);
  useEffect(() => {
    if (first.current) {
      first.current = false;
      return;
    }
    const heading = container.current?.querySelector<HTMLElement>("h2");
    const target = heading ?? container.current;
    if (target) {
      target.tabIndex = -1;
      target.classList.add("outline-none");
      target.focus();
    }
  }, [step]);
  return container;
}
