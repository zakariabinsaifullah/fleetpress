import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useEffect } from "react";

import { api, events, type AiSessionKind } from "@/lib/api";

const sessionsKey = (siteId: string) => ["ai-sessions", siteId] as const;
const sessionKey = (sessionId: string) => ["ai-session", sessionId] as const;

export function useAiSessions(siteId: string) {
  return useQuery({ queryKey: sessionsKey(siteId), queryFn: () => api.listAiSessions(siteId) });
}

export function useAiSession(sessionId: string | null) {
  return useQuery({
    queryKey: sessionKey(sessionId ?? ""),
    queryFn: () => api.getAiSession(sessionId ?? ""),
    enabled: sessionId !== null,
  });
}

/** Keeps AI screens current: every message and status change reloads what shows it. */
export function useAiEvents(siteId: string) {
  const queryClient = useQueryClient();
  useEffect(() => {
    const reload = (sessionId: string) => {
      void queryClient.invalidateQueries({ queryKey: sessionKey(sessionId) });
      void queryClient.invalidateQueries({ queryKey: sessionsKey(siteId) });
    };
    const messages = events.onAiMessage((message) => reload(message.sessionId));
    const sessions = events.onAiSession((session) => {
      reload(session.id);
      // A finished apply phase may have changed the site's files or backups.
      void queryClient.invalidateQueries({ queryKey: ["sites"] });
    });
    return () => {
      void messages.then((stop) => stop());
      void sessions.then((stop) => stop());
    };
  }, [queryClient, siteId]);
}

export function useStartAiSession(siteId: string) {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: ({ kind, question }: { kind: AiSessionKind; question: string | null }) =>
      api.startAiSession(siteId, kind, question),
    onSuccess: () => void queryClient.invalidateQueries({ queryKey: sessionsKey(siteId) }),
  });
}

export function useAiAction(sessionId: string) {
  const queryClient = useQueryClient();
  const settled = () => void queryClient.invalidateQueries({ queryKey: sessionKey(sessionId) });
  return {
    approve: useMutation({ mutationFn: () => api.approveAiPlan(sessionId), onSettled: settled }),
    decline: useMutation({ mutationFn: () => api.declineAiPlan(sessionId), onSettled: settled }),
    stop: useMutation({ mutationFn: () => api.stopAiSession(sessionId), onSettled: settled }),
    ask: useMutation({ mutationFn: (question: string) => api.askAi(sessionId, question), onSettled: settled }),
    undo: useMutation({ mutationFn: (changeId: string) => api.undoAiChange(changeId), onSettled: settled }),
  };
}
