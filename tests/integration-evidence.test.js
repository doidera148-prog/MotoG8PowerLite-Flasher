import assert from "node:assert/strict";
import test from "node:test";
import { buildIntegrationEvidenceExport } from "../web/integration-evidence.js";

const generatedAt = "2026-12-31T23:59:00.000Z";

test("exports the versioned XT2055-2 evidence schema", () => {
  const report = buildIntegrationEvidenceExport(generatedAt);
  assert.equal(report.schema, "motog8powerlite-flasher/mediatek-integration-evidence");
  assert.equal(report.schema_version, 1);
  assert.equal(report.generated_at, generatedAt);
  assert.equal(report.project, "MotoG8PowerLite-Flasher");
  assert.deepEqual(report.target, { model: "Motorola XT2055-2", codename: "blackjack", platform: "MediaTek MT6765" });
});

test("keeps every authorization and write gate fail-closed", () => {
  const report = buildIntegrationEvidenceExport(generatedAt);
  assert.deepEqual(report.assessment, {
    decision: "NOT_APPROVED",
    active_transport_allowed: false,
    device_write_operations_enabled: false,
    evidence_report_is_authorization: false,
    evidence_report_is_live_vendor_verification: false
  });
  assert.equal(report.gates.length, 8);
  assert.ok(report.gates.every((gate) => ["Parcial", "Pendente", "Bloqueado"].includes(gate.status)));
  assert.ok(report.gates.every((gate) =>
    typeof gate.gate === "string" && typeof gate.evidence_basis === "string" &&
    typeof gate.evidence_class === "string" && typeof gate.confidence === "string" &&
    Array.isArray(gate.references) && gate.references.length > 0 &&
    typeof gate.limitations === "string"
  ));
});

test("exports USB descriptor observations without asserting handset identity or authorization", () => {
  const report = buildIntegrationEvidenceExport(generatedAt);
  assert.deepEqual(report.usb_observation_semantics, {
    scope: "DESCRIPTOR_ONLY",
    handset_model_verified_by_usb: false,
    protocol_session_started: false,
    service_authorization_verified: false,
    active_transport_allowed: false,
    note: "VID/PID e interfaces são observações do barramento USB; não identificam criptograficamente o aparelho nem demonstram prontidão BROM, sessão de protocolo ou autorização Motorola."
  });
  assert.equal(report.assessment.decision, "NOT_APPROVED");
  assert.equal(report.assessment.active_transport_allowed, false);
});

test("declares sensitive data categories excluded", () => {
  const report = buildIntegrationEvidenceExport(generatedAt);
  assert.deepEqual(report.privacy, {
    contains_device_serial: false,
    contains_imei: false,
    contains_credentials_or_tokens: false,
    contains_local_file_paths: false,
    contains_firmware_payload: false
  });
  const serialized = JSON.stringify(report);
  assert.doesNotMatch(serialized, /(?:\/home\/|[A-Z]:\\Users\\|IMEI\s*[:=]|serial_number\s*[:=])/i);
});

test("does not turn documentary evidence into an authorization artifact", () => {
  const report = buildIntegrationEvidenceExport(generatedAt);
  assert.match(report.disclaimer, /Não é atestado/);
  assert.match(report.disclaimer, /autorização de serviço/);
  assert.match(report.disclaimer, /gravação/);
  assert.equal(report.assessment.active_transport_allowed, false);
  assert.equal(report.assessment.device_write_operations_enabled, false);
});
