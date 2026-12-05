import { createContext, useContext, useEffect, useState } from "react";
import { useApi, errMsg, ldapToken, setLdapToken } from "@/lib/api";

const MeContext = createContext(null);
const ADMIN_ROLES = ["super_admin", "org_admin", "admin", "client_admin"];
const FORM_ADMIN_ROLES = ["super_admin", "org_admin", "admin", "client_admin", "qa_manager"];
const QA_ROLES = ["super_admin", "org_admin", "admin", "qa_manager", "qa_auditor"];
// Same lists as backend-rs/src/routes/performance.rs
const PERFORMANCE_MANAGERS = ["super_admin", "org_admin", "admin", "client_admin", "ops_manager", "qa_manager"];
const PERFORMANCE_VIEWERS = [...PERFORMANCE_MANAGERS, "team_lead"];
const STAFF = [
  "super_admin",
  "org_admin",
  "admin",
  "client_admin",
  "ops_manager",
  "qa_manager",
  "qa_auditor",
  "team_lead",
  "trainer",
  "knowledge_manager",
  "auditor",
];

export function MeProvider({ children }) {
  const api = useApi();
  const [me, setMe] = useState(null);
  const [error, setError] = useState("");
  useEffect(() => {
    api.get("/me").then((r) => setMe(r.data)).catch((e) => {
      if (ldapToken() && e?.response?.status === 401) { setLdapToken(null); window.location.href = "/ldap-login"; return; }
      setError(errMsg(e));
    });
  }, [api]);
  if (error) return <p className="p-8 text-rose-400" data-testid="me-error">{error}</p>;
  if (!me) return <div className="p-8 label-mono" data-testid="me-loading">Loading workspace…</div>;
  const value = {
    me,
    isStaff: STAFF.includes(me.role),
    isQA: QA_ROLES.includes(me.role),
    isAdmin: ADMIN_ROLES.includes(me.role),
    canEditForms: FORM_ADMIN_ROLES.includes(me.role),
    canViewPerformance: PERFORMANCE_VIEWERS.includes(me.role),
    canManagePerformance: PERFORMANCE_MANAGERS.includes(me.role),
  };
  return <MeContext.Provider value={value}>{children}</MeContext.Provider>;
}

export const useMe = () => useContext(MeContext);
export const ROLE_LABELS = {
  super_admin: "Super Admin",
  org_admin: "Org Admin",
  admin: "Admin",
  client_admin: "Client Admin",
  ops_manager: "Ops Manager",
  qa_manager: "QA Manager",
  qa_auditor: "QA Auditor",
  team_lead: "Team Lead",
  trainer: "Trainer",
  knowledge_manager: "Knowledge Manager",
  auditor: "Auditor",
  agent: "Agent",
};
