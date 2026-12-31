import { invoke, isTauri } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";

const refreshButton = document.querySelector("#refresh-devices");
const inspectButton = document.querySelector("#inspect-firmware");
const verifyPayloadButton = document.querySelector("#verify-payload");
const payloadResult = document.querySelector("#payload-result");
const selectFirmwareButton = document.querySelector("#select-firmware");
const deviceState = document.querySelector("#device-state");
const firmwarePath = document.querySelector("#firmware-path");
const firmwareResult = document.querySelector("#firmware-result");
const preflightButton = document.querySelector("#inspect-preflight");
const mediatekUsbButton = document.querySelector("#inspect-mediatek-usb");
const mediatekUsbResult = document.querySelector("#mediatek-usb-result");

const mediatekUsbHistory = [];
const MAX_MEDIATEK_USB_HISTORY = 10;

function renderMediaTekUsbHistory() {
  const historyTarget = document.querySelector("#mediatek-usb-history");
  const list = document.createElement("ol");

  for (const snapshot of mediatekUsbHistory) {
    const item = document.createElement("li");
    item.textContent = snapshot;
    list.append(item);
  }

  historyTarget.replaceChildren(list);
  historyTarget.dataset.state = mediatekUsbHistory.length ? "success" : "idle";
}

function renderMediaTekUsb(report) {
  const devices = report.devices ?? [];
  const warnings = (report.warnings ?? []).map((warning) => `Aviso de enumeração: ${warning}`);
  const stages = devices.reduce((counts, device) => {
    counts[device.stage] = (counts[device.stage] ?? 0) + 1;
    return counts;
  }, {});
  const summary = report.state === "inconclusive"
    ? "Enumeração inconclusiva: houve falha ao ler descritores e nenhum dispositivo MediaTek pôde ser confirmado."
    : report.state === "not_detected"
      ? "Nenhum dispositivo com VID MediaTek visível nesta captura. Isso não prova ausência de BROM; energia, cabo, porta e driver podem afetar a enumeração."
      : `${devices.length} dispositivo(s) MediaTek; BROM: ${stages.boot_rom_observed ?? 0}; Preloader: ${stages.preloader_observed ?? 0}; ambíguo: ${stages.ambiguous ?? 0}.`;

  const historyEntry = `${new Date().toLocaleTimeString("pt-BR")} — ${summary}`;
  mediatekUsbHistory.unshift(historyEntry);
  mediatekUsbHistory.splice(MAX_MEDIATEK_USB_HISTORY);
  renderMediaTekUsbHistory();

  if (devices.length === 0) {
    mediatekUsbResult.textContent = [summary, ...warnings].join("\n");
    mediatekUsbResult.dataset.state = warnings.length ? "warning" : "idle";
    return;
  }

  const list = document.createElement("dl");
  for (const device of devices) {
    const term = document.createElement("dt");
    const detail = document.createElement("dd");
    term.textContent = `USB ${device.vendor_id.toUpperCase()}:${device.product_id.toUpperCase()}`;
    const stage = device.stage === "boot_rom_observed"
      ? "BROM observado por VID/PID 0E8D:0003 (mapeamento comunitário específico MT6765/XT2055-2; não é atestado criptográfico)"
      : device.stage === "preloader_observed"
        ? "Preloader observado (PID 0E8D:2000 documentado no AOSP)"
        : "MediaTek observado; estágio não confirmado";
    const identityBoundary = "Identidade do modelo: não verificada. VID/PID e descritores USB não comprovam que o aparelho seja um XT2055-2.";
    const interfaces = device.interfaces.map((item) =>
      `IF ${item.interface_number}/${item.alternate_setting} · classe ${item.class_code.toString(16).padStart(2, "0")} · subclasse ${item.subclass_code.toString(16).padStart(2, "0")} · protocolo ${item.protocol_code.toString(16).padStart(2, "0")}`
    );
    const warnings = (device.descriptor_warnings ?? []).map((warning) => `Aviso: ${warning}`);
    detail.textContent = [identityBoundary, stage, ...interfaces, ...warnings].join(" · ");
    list.append(term, detail);
  }
  mediatekUsbResult.replaceChildren(list);
  if (warnings.length) {
    const warningList = document.createElement("p");
    warningList.textContent = warnings.join(" · ");
    mediatekUsbResult.append(warningList);
  }
  mediatekUsbResult.dataset.state = warnings.length ? "warning" : "success";
  mediatekUsbResult.prepend(document.createTextNode(summary + "\n"));
}

mediatekUsbButton.addEventListener("click", async () => {
  if (!isTauri()) return showError(mediatekUsbResult, "A enumeração USB está disponível no aplicativo desktop Tauri.");
  mediatekUsbButton.disabled = true;
  mediatekUsbResult.textContent = "Enumerando descritores USB MediaTek sem abrir dispositivos…";
  try {
    renderMediaTekUsb(await invoke("inspect_mediatek_usb"));
  } catch (error) {
    showError(mediatekUsbResult, String(error));
  } finally {
    mediatekUsbButton.disabled = false;
  }
});


const preflightResult = document.querySelector("#preflight-result");

function showError(target, message) {
  target.textContent = message;
  target.dataset.state = "error";
}

function renderFirmware(report) {
  const rows = [
    ["Tamanho do ZIP", `${report.archive_size.toLocaleString("pt-BR")} bytes`],
    ["SHA-256", report.sha256],
    ["Entradas ZIP", report.entries.toLocaleString("pt-BR")],
    ["Tamanho expandido declarado", `${report.expanded_size.toLocaleString("pt-BR")} bytes`],
    ["Scatter", report.scatter_project ?? "Não encontrado"],
    ["Plataforma", report.scatter_platform ?? "Não declarada"],
    ["Armazenamento", report.scatter_storage ?? "Não declarado"],
    ["Partições inventariadas", report.scatter_partitions],
    ["Imagens referenciadas presentes", report.downloadable_images_present],
    ["Imagens referenciadas ausentes", report.downloadable_images_missing],
    ["Autenticidade", report.authenticity],
    ["Gravação habilitada", report.write_operations_enabled ? "Sim" : "Não"]
  ];
  const list = document.createElement("dl");
  for (const [label, value] of rows) {
    const term = document.createElement("dt");
    const detail = document.createElement("dd");
    term.textContent = label;
    detail.textContent = String(value);
    list.append(term, detail);
  }
  firmwareResult.replaceChildren(list);
  firmwareResult.dataset.state = "success";
}

refreshButton.addEventListener("click", async () => {
  if (!isTauri()) return showError(deviceState, "A interface precisa ser iniciada pelo aplicativo desktop Tauri.");
  refreshButton.disabled = true;
  deviceState.textContent = "Consultando ADB e Fastboot…";
  try {
    const report = await invoke("discover_devices");
    const lines = [];
    if (report.adb_error) lines.push(`ADB: ${report.adb_error}`);
    else lines.push(`ADB: ${report.adb_devices.length ? report.adb_devices.join(" · ") : "nenhum dispositivo"}`);
    if (report.fastboot_error) {
      lines.push(`Fastboot: ${report.fastboot_error}`);
    } else {
      let fastbootLine = `Fastboot: ${report.fastboot_devices} dispositivo(s)`;
      if (report.fastboot_product) fastbootLine += ` · Produto: ${report.fastboot_product}`;
      if (report.fastboot_unlocked) {
        const unlocked = report.fastboot_unlocked.toLowerCase();
        const state = unlocked === "no" || unlocked === "false" || unlocked === "0"
          ? "não"
          : unlocked === "yes" || unlocked === "true" || unlocked === "1"
            ? "sim"
            : report.fastboot_unlocked;
        fastbootLine += ` · Bootloader desbloqueado: ${state}`;
      }
      lines.push(fastbootLine);
      if (report.fastboot_identity_error) lines.push(report.fastboot_identity_error);
    }
    deviceState.textContent = lines.join("\n");
  } catch (error) {
    showError(deviceState, String(error));
  } finally {
    refreshButton.disabled = false;
  }
});

selectFirmwareButton.addEventListener("click", async () => {
  if (!isTauri()) return showError(firmwareResult, "A seleção de arquivos está disponível no aplicativo desktop Tauri.");
  selectFirmwareButton.disabled = true;
  try {
    const selected = await open({
      multiple: false,
      directory: false,
      filters: [{ name: "Firmware ZIP", extensions: ["zip"] }]
    });
    if (typeof selected === "string") {
      firmwarePath.value = selected;
      firmwareResult.textContent = "ZIP selecionado. Execute a inspeção para analisar o pacote.";
      firmwareResult.dataset.state = "idle";
      sparseResult.textContent = "A análise Sparse ainda não foi executada.";
      sparseResult.dataset.state = "idle";
      preflightResult.textContent = "A verificação de compatibilidade ainda não foi executada.";
      preflightResult.dataset.state = "idle";
      payloadResult.textContent = "A verificação integral ainda não foi executada.";
      payloadResult.dataset.state = "idle";
    }
  } catch (error) {
    showError(firmwareResult, `Não foi possível abrir o seletor de arquivos: ${String(error)}`);
  } finally {
    selectFirmwareButton.disabled = false;
  }
});

inspectButton.addEventListener("click", async () => {
  if (!isTauri()) return showError(firmwareResult, "A inspeção local está disponível no aplicativo desktop Tauri.");
  const path = firmwarePath.value.trim();
  if (!path) return showError(firmwareResult, "Informe o caminho do arquivo ZIP.");
  inspectButton.disabled = true;
  firmwareResult.textContent = "Inspecionando o arquivo local…";
  try {
    renderFirmware(await invoke("inspect_firmware", { path }));
  } catch (error) {
    showError(firmwareResult, String(error));
  } finally {
    inspectButton.disabled = false;
  }
});

verifyPayloadButton.addEventListener("click", async () => {
  if (!isTauri()) return showError(payloadResult, "A verificação está disponível no aplicativo desktop Tauri.");
  const path = firmwarePath.value.trim();
  if (!path) return showError(payloadResult, "Selecione ou informe primeiro o caminho do firmware ZIP.");
  verifyPayloadButton.disabled = true;
  payloadResult.textContent = "Lendo todos os payloads em fluxo e validando CRC-32. Em pacotes grandes, isso pode levar vários minutos…";
  try {
    const report = await invoke("verify_firmware_payload", { path });
    const list = document.createElement("dl");
    const rows = [
      ["Entradas verificadas", report.verified_entries.toLocaleString("pt-BR")],
      ["Bytes expandidos verificados", formatBytes(report.verified_uncompressed_bytes)],
      ["Autenticidade", report.authenticity]
    ];
    for (const [label, value] of rows) {
      const term = document.createElement("dt");
      const detail = document.createElement("dd");
      term.textContent = label;
      detail.textContent = value;
      list.append(term, detail);
    }
    payloadResult.replaceChildren(list);
    payloadResult.dataset.state = "success";
  } catch (error) {
    showError(payloadResult, String(error));
  } finally {
    verifyPayloadButton.disabled = false;
  }
});

const sparseButton = document.querySelector("#inspect-sparse");
const sparseResult = document.querySelector("#sparse-result");

function formatBytes(value) {
  return value == null ? "—" : `${Number(value).toLocaleString("pt-BR")} bytes`;
}

function renderSparse(entries) {
  const container = document.createElement("div");
  for (const entry of entries) {
    const section = document.createElement("section");
    section.className = "sparse-entry";
    const heading = document.createElement("h3");
    heading.textContent = entry.name;
    section.append(heading);

    if (!entry.present) {
      const missing = document.createElement("p");
      missing.textContent = "Não encontrada no ZIP.";
      section.append(missing);
    } else {
      const values = [
        ["Formato", entry.format ?? "Não identificado"],
        ["Tamanho lógico", formatBytes(entry.logical_size)],
        ["Bloco", entry.block_size ? `${entry.block_size.toLocaleString("pt-BR")} bytes` : "—"],
        ["Blocos totais", entry.total_blocks?.toLocaleString("pt-BR") ?? "—"],
        ["Chunks RAW", entry.raw_chunks?.toLocaleString("pt-BR") ?? "—"],
        ["Blocos RAW", entry.raw_blocks?.toLocaleString("pt-BR") ?? "—"],
        ["Chunks FILL", entry.fill_chunks?.toLocaleString("pt-BR") ?? "—"],
        ["Blocos FILL", entry.fill_blocks?.toLocaleString("pt-BR") ?? "—"],
        ["Chunks DONT_CARE", entry.dont_care_chunks?.toLocaleString("pt-BR") ?? "—"],
        ["Blocos DONT_CARE", entry.dont_care_blocks?.toLocaleString("pt-BR") ?? "—"]
      ];
      const list = document.createElement("dl");
      for (const [label, value] of values) {
        const term = document.createElement("dt");
        const detail = document.createElement("dd");
        term.textContent = label;
        detail.textContent = String(value);
        list.append(term, detail);
      }
      section.append(list);
    }
    container.append(section);
  }
  sparseResult.replaceChildren(container);
  sparseResult.dataset.state = "success";
}

sparseButton.addEventListener("click", async () => {
  if (!isTauri()) return showError(sparseResult, "A análise está disponível no aplicativo desktop Tauri.");
  const path = firmwarePath.value.trim();
  if (!path) return showError(sparseResult, "Inspecione ou informe primeiro o caminho do firmware ZIP.");
  sparseButton.disabled = true;
  sparseResult.textContent = "Analisando imagens Sparse em streaming, sem extração…";
  try {
    renderSparse(await invoke("inspect_sparse_images", { path }));
  } catch (error) {
    showError(sparseResult, String(error));
  } finally {
    sparseButton.disabled = false;
  }
});


function renderPreflight(report) {
  const heading = document.createElement("p");
  heading.textContent = report.disposition;
  heading.className = "preflight-disposition";
  const list = document.createElement("dl");
  for (const check of report.checks) {
    const term = document.createElement("dt");
    const detail = document.createElement("dd");
    term.textContent = check.name;
    const status = document.createElement("strong");
    status.className = `check-status status-${check.status}`;
    status.textContent = check.status;
    const observed = check.observed ?? "Não disponível";
    detail.append(status, document.createTextNode(` Esperado: ${check.expected} · Observado: ${observed}. ${check.detail}`));
    list.append(term, detail);
  }
  const authenticity = document.createElement("p");
  authenticity.textContent = report.authenticity;
  const writes = document.createElement("p");
  writes.textContent = `Operações de gravação habilitadas: ${report.write_operations_enabled ? "Sim" : "Não"}`;
  preflightResult.replaceChildren(heading, list, authenticity, writes);
  preflightResult.dataset.state = "success";
}

preflightButton.addEventListener("click", async () => {
  if (!isTauri()) return showError(preflightResult, "O preflight está disponível no aplicativo desktop Tauri.");
  const path = firmwarePath.value.trim();
  if (!path) return showError(preflightResult, "Selecione ou informe primeiro o caminho do firmware ZIP.");
  preflightButton.disabled = true;
  preflightResult.textContent = "Consultando identidade ADB/Fastboot e comparando metadados do firmware…";
  try {
    renderPreflight(await invoke("inspect_preflight", { path }));
  } catch (error) {
    showError(preflightResult, String(error));
  } finally {
    preflightButton.disabled = false;
  }
});


const integrationEvidence = [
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
    detail: "Nenhum DA aprovado para esta variante, origem verificável e digest autorizado foram estabelecidos.",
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

function renderIntegrationEvidence() {
  const target = document.querySelector("#integration-evidence");
  const summary = document.createElement("p");
  summary.className = "evidence-decision";
  summary.textContent = "DECISÃO: NÃO APROVADO — transporte ativo e gravação permanecem desabilitados.";
  const list = document.createElement("div");
  list.className = "evidence-list";

  for (const item of integrationEvidence) {
    const row = document.createElement("section");
    row.className = "evidence-item";
    const heading = document.createElement("div");
    heading.className = "evidence-heading";
    const name = document.createElement("strong");
    name.textContent = item.gate;
    const status = document.createElement("span");
    status.className = `evidence-status evidence-${item.status.toLowerCase()}`;
    status.textContent = item.status;
    const detail = document.createElement("p");
    detail.textContent = item.detail;
    heading.append(name, status);
    row.append(heading, detail);
    list.append(row);
  }

  const note = document.createElement("p");
  note.className = "hint";
  note.textContent = "Este relatório é um retrato dos registros do repositório nesta versão, não uma verificação online ou certificação. Qualquer mudança de escopo exige revisão explícita e evidência documental.";
  target.replaceChildren(summary, list, note);
  target.dataset.state = "warning";
}

renderIntegrationEvidence();


function buildIntegrationEvidenceExport() {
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
    generated_at: new Date().toISOString(),
    project: "MotoG8PowerLite-Flasher",
    target: {
      model: "Motorola XT2055-2",
      codename: "blackjack",
      platform: "MediaTek MT6765"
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

document.querySelector("#export-integration-evidence").addEventListener("click", () => {
  const report = buildIntegrationEvidenceExport();
  const blob = new Blob([JSON.stringify(report, null, 2)], {
    type: "application/json;charset=utf-8"
  });
  const url = URL.createObjectURL(blob);
  const link = document.createElement("a");
  const date = report.generated_at.slice(0, 10);
  link.href = url;
  link.download = `mediatek-integration-evidence-${date}.json`;
  link.click();
  window.setTimeout(() => URL.revokeObjectURL(url), 0);
});
