import { useMutation, useQueryClient } from "@tanstack/react-query";
import { FileUp } from "lucide-react";
import { useRef, useState, type ChangeEvent, type FormEvent } from "react";
import { useTranslation } from "react-i18next";

import { ErrorNote } from "@/components/ErrorNote";
import { Field } from "@/components/Field";
import { Button } from "@/components/ui/button";
import { Label } from "@/components/ui/label";
import { Textarea } from "@/components/ui/textarea";
import { api, type Site } from "@/lib/api";

/** Lets the user log in with a private key they already have, instead of the FleetPress key. */
export function OwnKey({ site }: { site: Site }) {
  const { t } = useTranslation();
  const queryClient = useQueryClient();
  const fileInput = useRef<HTMLInputElement>(null);
  const [keyText, setKeyText] = useState("");
  const [passphrase, setPassphrase] = useState("");

  const useKey = useMutation({
    mutationFn: async () => {
      const key = await api.sshImportKey(t("connect.key.own.defaultLabel"), keyText, passphrase || null);
      await api.sshSaveServer(site.id, {
        host: site.sshHost ?? "",
        port: site.sshPort,
        user: site.sshUser ?? "",
        keyId: key.id,
      });
    },
    onSuccess: () => {
      // The private key and passphrase leave the form as soon as they are stored.
      setKeyText("");
      setPassphrase("");
      void queryClient.invalidateQueries({ queryKey: ["ssh-public-key", site.id] });
    },
  });

  const readFile = async (event: ChangeEvent<HTMLInputElement>) => {
    const file = event.target.files?.[0];
    if (file) {
      useKey.reset();
      setKeyText(await file.text());
    }
    event.target.value = "";
  };
  const submit = (event: FormEvent) => {
    event.preventDefault();
    useKey.mutate();
  };

  return (
    <form onSubmit={submit} className="flex flex-col gap-4 rounded-xl border bg-muted/30 p-5">
      <p className="text-sm">{t("connect.key.own.intro")}</p>
      <div className="flex flex-col gap-1.5">
        <div className="flex items-center justify-between gap-3">
          <Label htmlFor="own-private-key">{t("connect.key.own.keyText")}</Label>
          <input ref={fileInput} type="file" className="sr-only" tabIndex={-1} onChange={readFile} />
          <Button type="button" size="sm" variant="outline" onClick={() => fileInput.current?.click()}>
            <FileUp aria-hidden="true" />
            {t("connect.key.own.chooseFile")}
          </Button>
        </div>
        <Textarea
          id="own-private-key"
          rows={4}
          className="font-mono text-xs"
          spellCheck={false}
          autoComplete="off"
          value={keyText}
          onChange={(event) => {
            useKey.reset();
            setKeyText(event.target.value);
          }}
        />
      </div>
      <Field
        label={t("connect.key.own.passphrase")}
        type="password"
        optional
        value={passphrase}
        onChange={(event) => setPassphrase(event.target.value)}
      />
      {useKey.error ? <ErrorNote error={useKey.error} /> : null}
      {useKey.isSuccess ? (
        <p role="status" className="text-sm text-muted-foreground">
          {t("connect.key.own.inUse")}
        </p>
      ) : null}
      <div>
        <Button type="submit" variant="outline" disabled={keyText.trim() === "" || useKey.isPending}>
          {t("connect.key.own.submit")}
        </Button>
      </div>
    </form>
  );
}
