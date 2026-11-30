import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";

import {
  AlertDialog,
  AlertDialogContent,
  AlertDialogDescription,
  AlertDialogFooter,
  AlertDialogHeader,
  AlertDialogTitle,
} from "@/components/ui/alert-dialog";
import { Button } from "@/components/ui/button";
import { api, events } from "@/lib/api";

/**
 * The backend refuses to close the window during a run and asks here instead.
 * Offers to stop safely and then quit, or to keep running.
 */
export function CloseGuard() {
  const { t } = useTranslation();
  const [open, setOpen] = useState(false);
  const [closing, setClosing] = useState(false);

  useEffect(() => {
    const subscription = events.onCloseRequested(() => setOpen(true));
    return () => void subscription.then((stop) => stop());
  }, []);

  return (
    <AlertDialog open={open} onOpenChange={setOpen}>
      <AlertDialogContent>
        <AlertDialogHeader>
          <AlertDialogTitle>{t("runs.close.title")}</AlertDialogTitle>
          <AlertDialogDescription>{closing ? t("runs.close.closing") : t("runs.close.message")}</AlertDialogDescription>
        </AlertDialogHeader>
        <AlertDialogFooter>
          <Button variant="outline" disabled={closing} onClick={() => setOpen(false)}>
            {t("runs.close.keep")}
          </Button>
          <Button
            disabled={closing}
            onClick={() => {
              setClosing(true);
              void api.stopRunAndQuit();
            }}
          >
            {t("runs.close.stopAndQuit")}
          </Button>
        </AlertDialogFooter>
      </AlertDialogContent>
    </AlertDialog>
  );
}
