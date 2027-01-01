export const integrationEvidence = [
  {
    gate: "Identidade e variante XT2055-2",
    status: "Parcial",
    detail: "ADB/firmware já forneceram observações compatíveis com blackjack e MT6765; USB não atesta o modelo e a evidência não é criptográfica.",
    evidence_class: "observed_metadata",
    confidence: "limited_non_cryptographic",
    references: ["docs/ARCHITECTURE.md","docs/MEDIATEK_INTEGRATION_GATE.md"]
  },
  {
    gate: "Escopo de integração autorizado",
    status: "Bloqueado",
    detail: "Não há contrato público verificado que autorize este aplicativo independente a executar o fluxo de serviço.",
    evidence_class: "authorization_gap",
    confidence: "not_established",
    references: ["docs/MEDIATEK_INTEGRATION_GATE.md"]
  },
  {
    gate: "Procedência e integridade do DA",
    status: "Pendente",
    detail: "Existe candidato público MT6765_moto_xt2055.bin com SHA-256 e estrutura DADA inspecionados; aprovação Motorola, compatibilidade exata XT2055-2 e autorização de uso/serviço não foram estabelecidas.",
    evidence_class: "artifact_provenance_gap",
    confidence: "not_established",
    references: ["docs/MEDIATEK_INTEGRATION_GATE.md"]
  },
  {
    gate: "Contrato SLA/DAA/SBC e autenticação",
    status: "Pendente",
    detail: "Protocolo, credenciais, respostas esperadas e limites de autorização não estão documentados para integração.",
    evidence_class: "authentication_contract_gap",
    confidence: "not_established",
    references: ["docs/MEDIATEK_INTEGRATION_GATE.md"]
  },
  {
    gate: "Transporte BROM e ciclo de sessão",
    status: "Parcial",
    detail: "BROM é o caminho de recuperação definido para o projeto; transporte ativo, handshake e ciclo de sessão continuam não implementados.",
    evidence_class: "maintainer_requirement_and_vendor_public_troubleshooting",
    confidence: "limited_documentary",
    references: ["docs/MOTOROLA_OFFICIAL_FLOW.md","https://rsd.motorola.com/cs/servlets/guides?action=viewAllGuides"]
  },
  {
    gate: "Firmware e mapa de partições",
    status: "Parcial",
    detail: "Inventário ZIP/Scatter/Sparse e CRC podem validar estrutura; autenticidade, canal oficial e plano de escrita não foram aprovados.",
    evidence_class: "local_package_structure_inspection",
    confidence: "structural_only",
    references: ["docs/ARCHITECTURE.md","docs/MEDIATEK_INTEGRATION_GATE.md"]
  },
  {
    gate: "Falhas e recuperação segura",
    status: "Pendente",
    detail: "Não existe procedimento autorizado documentado para timeout, desconexão, falha de autenticação ou recuperação de sessão.",
    evidence_class: "failure_recovery_documentation_gap",
    confidence: "not_established",
    references: ["docs/MEDIATEK_INTEGRATION_GATE.md"]
  },
  {
    gate: "Testes e controles de release",
    status: "Parcial",
    detail: "CI cobre diagnósticos e shell desktop; testes ativos em hardware e revisão de operações destrutivas não estão aprovados.",
    evidence_class: "automated_software_ci_only",
    confidence: "software_checks_only",
    references: ["GitHub Actions CI for the repository","docs/MEDIATEK_INTEGRATION_GATE.md"]
  }
];

export function buildIntegrationEvidenceExport(generatedAt = new Date().toISOString()) {
  const evidence = integrationEvidence.map((item) => ({
    gate: item.gate,
    status: item.status,
    evidence_basis: item.detail,
    evidence_class: item.evidence_class,
    confidence: item.confidence,
    references: item.references,
    limitations: "Status documental parcial ou ausente não satisfaz o critério e não concede autorização."
  }));

  return {
    schema: "motog8powerlite-flasher/mediatek-integration-evidence",
    schema_version: 1,
    generated_at: generatedAt,
    project: "MotoG8PowerLite-Flasher",
    target: {
      model: "Motorola XT2055-2",
      codename: "blackjack",
      platform: "MediaTek MT6765"
    },
    usb_observation_semantics: {
      scope: "DESCRIPTOR_ONLY",
      handset_model_verified_by_usb: false,
      protocol_session_started: false,
      service_authorization_verified: false,
      active_transport_allowed: false,
      note: "VID/PID e interfaces são observações do barramento USB; não identificam criptograficamente o aparelho nem demonstram prontidão BROM, sessão de protocolo ou autorização Motorola."
    },
    assessment: {
      decision: "NOT_APPROVED",
      active_transport_allowed: false,
      device_write_operations_enabled: false,
      evidence_report_is_authorization: false,
      evidence_report_is_live_vendor_verification: false
    },
    gates: evidence,
    privacy: {
      contains_device_serial: false,
      contains_imei: false,
      contains_credentials_or_tokens: false,
      contains_local_file_paths: false,
      contains_firmware_payload: false
    },
    disclaimer: "Relatório estático baseado nos registros documentais desta versão. Não é atestado do dispositivo, autenticação Motorola, autorização de serviço nem aprovação para handshake BROM, envio de DA, acesso à memória ou gravação."
  };
}

