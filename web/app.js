import { invoke, isTauri } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";
import { integrationEvidence, buildIntegrationEvidenceExport } from "./integration-evidence.js";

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
const mediatekUsbWatchButton = document.querySelector("#watch-mediatek-usb");
const mediatekUsbTimelineResult = document.querySelector("#mediatek-usb-timeline-result");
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
  const hasDescriptorWarnings = devices.some((device) => (device.descriptor_warnings ?? []).length > 0);
  const stages = devices.reduce((counts, device) => {
    counts[device.stage] = (counts[device.stage] ?? 0) + 1;
    return counts;
  }, {});
  const summary = report.state === "inconclusive"
    ? "Enumeração inconclusiva: houve falha ao ler descritores e nenhum dispositivo MediaTek pôde ser confirmado."
    : report.state === "not_detected"
      ? "Nenhum dispositivo com VID MediaTek visível nesta captura. Isso não prova ausência de BROM; energia, cabo, porta e driver podem afetar a enumeração."
      : `${devices.length} dispositivo(s) MediaTek; candidato BROM: ${stages.boot_rom_candidate ?? 0}; Preloader exato: ${stages.preloader_pid_matched ?? 0}; outros PIDs Preloader: ${stages.preloader_candidate ?? 0}; ambíguo: ${stages.ambiguous ?? 0}.`;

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
    const stage = device.stage === "boot_rom_candidate"
      ? "Candidato a BROM pelo VID/PID 0E8D:0003 (relato comunitário específico MT6765/XT2055-2; não confirma estágio, identidade nem sessão ativa)"
      : device.stage === "preloader_pid_matched"
        ? "PID 0E8D:2000 correspondente ao Preloader (handshake não confirmado)"
        : device.stage === "preloader_candidate"
          ? "PID candidato Preloader (lista pública MTKClient; requer confirmação no aparelho)"
          : "MediaTek observado; estágio não confirmado";
    const identityBoundary = "Identidade do modelo: não verificada. VID/PID e descritores USB não comprovam que o aparelho seja um XT2055-2.";
    const interfaces = device.interfaces.map((item) => {
      const endpoints = (item.endpoints ?? []).map((endpoint) =>
        `EP 0x${endpoint.address.toString(16).padStart(2, "0")} ${endpoint.direction}/${endpoint.transfer_type} · pacote ${endpoint.max_packet_size} B · intervalo ${endpoint.interval}`
      );
      return `IF ${item.interface_number}/${item.alternate_setting} · classe ${item.class_code.toString(16).padStart(2, "0")} · subclasse ${item.subclass_code.toString(16).padStart(2, "0")} · protocolo ${item.protocol_code.toString(16).padStart(2, "0")}${item.has_bulk_in_out_pair ? " · par BULK IN/OUT disponível (candidato a transporte; não testado)" : ""}${endpoints.length ? " · " + endpoints.join(" · ") : ""}`;
    });
    const warnings = (device.descriptor_warnings ?? []).map((warning) => `Aviso: ${warning}`);
    const session = device.session_state === "not_attempted"
      ? "Sessão de protocolo: não iniciada — nenhum handshake, DA ou autenticação foi executado"
      : "Estado de sessão desconhecido";
    detail.textContent = [identityBoundary, stage, session, ...interfaces, ...warnings].join(" · ");
    list.append(term, detail);
  }
  mediatekUsbResult.replaceChildren(list);
  if (warnings.length) {
    const warningList = document.createElement("p");
    warningList.textContent = warnings.join(" · ");
    mediatekUsbResult.append(warningList);
  }
  mediatekUsbResult.dataset.state = warnings.length || hasDescriptorWarnings ? "warning" : "success";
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


mediatekUsbWatchButton.addEventListener("click", async () => {
  if (!isTauri()) return showError(mediatekUsbTimelineResult, "A observação temporizada está disponível no aplicativo desktop Tauri.");
  mediatekUsbWatchButton.disabled = true;
  mediatekUsbTimelineResult.textContent = "Observando enumeração USB por 12 segundos. Conecte o aparelho desligado durante esta janela…";
  mediatekUsbTimelineResult.dataset.state = "idle";
  try {
    const report = await invoke("observe_mediatek_usb_window", { windowMs: 12000 });
    const summary = document.createElement("p");
    summary.textContent = `Janela: ${(report.elapsed_ms / 1000).toFixed(1)} s · capturas: ${report.samples} · candidato BROM: ${report.brom_candidate_samples} amostras · Preloader: ${report.preloader_samples} · inconclusivas: ${report.inconclusive_samples}.`;
    const timing = document.createElement("p");
    const firstSeen = report.brom_first_seen_ms == null ? "não observado" : `+${report.brom_first_seen_ms} ms`;
    const lastSeen = report.brom_last_seen_ms == null ? "não observado" : `+${report.brom_last_seen_ms} ms`;
    const span = report.brom_observed_span_ms == null ? "—" : `${report.brom_observed_span_ms} ms entre primeira e última amostra`;
    const preloaderAfter = report.preloader_after_brom_ms == null ? "não observado após BROM" : `+${report.preloader_after_brom_ms} ms`;
    timing.textContent = `BROM candidato: primeira amostra ${firstSeen}; última ${lastSeen}; intervalo observado ${span}; desconexões ${report.brom_disconnect_events}. Preloader após BROM: ${preloaderAfter}.`;
    const classificationLabels = {
      no_brom_candidate_observed: "Nenhum candidato BROM observado",
      preloader_without_brom_candidate: "PID candidato Preloader sem candidato BROM observado",
      brom_candidate_then_preloader: "Candidato BROM → PID Preloader observado",
      brom_candidate_then_disconnect: "Candidato BROM → desconexão",
      brom_disconnect_then_reappeared: "Candidato BROM → desconexão → candidato BROM novamente",
      brom_candidate_observed_no_transition: "Candidato BROM observado; sem transição posterior"
    };
    const classification = document.createElement("p");
    classification.textContent = `Classificação da sequência: ${classificationLabels[report.sequence_classification] ?? "Sequência não classificada"} — ${report.sequence_note ?? "Sem observação adicional."}`;
    const boundary = document.createElement("p");
    boundary.className = "hint";
    boundary.textContent = report.brom_candidate_samples > 0
      ? "0E8D:0003 apareceu em uma ou mais capturas. Isso confirma somente a observação do VID/PID candidato, não uma sessão BROM ativa nem identidade do aparelho."
      : "Nenhuma captura observou 0E8D:0003. Uma janela USB muito curta pode ocorrer entre amostras; repita com o observador iniciado antes de conectar.";
    const list = document.createElement("ol");
    for (const event of report.events) {
      const item = document.createElement("li");
      const changes = [];
      if (event.connected.length) changes.push(`conectou: ${event.connected.join(", ")}`);
      if (event.disconnected.length) changes.push(`desconectou: ${event.disconnected.join(", ")}`);
      item.textContent = `+${event.elapsed_ms} ms — ${changes.join(" · ") || "estado alterado"} · presentes: ${event.present.join(", ") || "nenhum"}`;
      list.append(item);
    }
    if (report.events.length === 0) {
      const item = document.createElement("li");
      item.textContent = "Nenhuma transição de enumeração observada durante a janela.";
      list.append(item);
    }
    mediatekUsbTimelineResult.replaceChildren(summary, timing, classification, boundary, list);
    mediatekUsbTimelineResult.dataset.state = report.inconclusive_samples ? "warning" : "success";
  } catch (error) {
    showError(mediatekUsbTimelineResult, String(error));
  } finally {
    mediatekUsbWatchButton.disabled = false;
  }
});


const identifyPreloaderButton = document.querySelector("#identify-mediatek-preloader");
identifyPreloaderButton.addEventListener("click", async () => {
  const target = mediatekUsbResult;
  if (!isTauri()) return showError(target, "O handshake Preloader está disponível no aplicativo desktop Tauri.");
  identifyPreloaderButton.disabled = true;
  target.textContent = "Procurando porta MediaTek Preloader e executando somente handshake + identificação HWCODE/HW/SW…";
  target.dataset.state = "idle";
  try {
    const report = await invoke("identify_mediatek_preloader");
    const statusLabels = {
      enumeration_failed: "Falha ao enumerar portas seriais USB",
      no_candidate_ports: "Nenhuma porta candidata 0E8D:2000 encontrada",
      identified: "Identificação Preloader concluída",
      port_open_failed: "Porta candidata encontrada, mas não pôde ser aberta",
      handshake_failed: "Porta aberta, mas o handshake expirou",
      handshake_rejected: "O dispositivo rejeitou a sequência de handshake",
      protocol_timeout: "Handshake aceito, mas a resposta de identificação expirou",
      protocol_failed: "Handshake concluído, mas resposta de identificação inválida",
      io_failed: "Falha de comunicação serial durante o handshake ou identificação",
      mixed_results: "Resultado misto: algumas portas responderam e outras falharam"
    };
    const lines = [
      `Resultado: ${statusLabels[report.status] ?? report.status}`,
      `Portas candidatas 0E8D:2000: ${report.candidate_ports}`,
      `Identificações protocolares válidas: ${report.identified_devices.length}`,
      `Falhas ao abrir porta: ${report.port_open_failures ?? 0} · timeouts de handshake: ${report.handshake_failures ?? 0} · handshakes rejeitados: ${report.handshake_rejections ?? 0}`,
      `Timeouts de resposta: ${report.protocol_timeouts ?? 0} · respostas protocolares inválidas: ${report.protocol_failures ?? 0} · falhas de I/O: ${report.io_failures ?? 0}`,
      ...report.identified_devices.flatMap((device) => [
        `HWCODE 0x${device.hw_code.toString(16).padStart(4, "0").toUpperCase()} — ${device.matches_mt6765 ? "HWCODE corresponde ao valor esperado para MT6765; não identifica o modelo do aparelho" : "HWCODE não corresponde ao valor esperado para MT6765"}`,
        `HW subcode 0x${device.hw_sub_code.toString(16).padStart(4, "0").toUpperCase()} · HW version 0x${device.hw_version.toString(16).padStart(4, "0").toUpperCase()} · SW version 0x${device.sw_version.toString(16).padStart(4, "0").toUpperCase()}`
      ]),
      ...(report.warnings ?? []).map((warning) => `Aviso: ${warning}`),
      "Escopo: handshake Preloader, GET_HW_CODE e GET_HW_SW_VER somente. Nenhum MEID/SOC-ID, DA, autenticação, memória ou partição foi acessado."
    ];
    target.textContent = lines.join("\n");
    target.dataset.state = report.status === "identified" ? "success" : "warning";
  } catch (error) {
    showError(target, String(error));
  } finally {
    identifyPreloaderButton.disabled = false;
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
    ["Flashfile XML", report.flashfile_root ?? "Não encontrado"],
    ["Elementos no Flashfile", report.flashfile_element_count ?? 0],
    ["Operações declaradas no XML", (report.flashfile_operations ?? []).join(", ") || "Nenhuma identificada"],
    ["Referências do Flashfile presentes", report.flashfile_files_present ?? 0],
    ["Referências do Flashfile ausentes", report.flashfile_files_missing ?? 0],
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
  const content = [list];
  if (Array.isArray(report.case_insensitive_collisions) && report.case_insensitive_collisions.length > 0) {
    const heading = document.createElement("h3");
    heading.textContent = "Colisões de nomes entre plataformas";
    const note = document.createElement("p");
    note.textContent = "Aviso: estes caminhos diferem apenas por maiúsculas/minúsculas em ASCII. A resolução continua exigindo correspondência exata; nenhuma equivalência é presumida. Colisões Unicode não são normalizadas.";
    const collisionList = document.createElement("ul");
    for (const names of report.case_insensitive_collisions) {
      const item = document.createElement("li");
      item.textContent = names.join(" · ");
      collisionList.append(item);
    }
    content.push(heading, note, collisionList);
  }
  if (Array.isArray(report.flashfile_references) && report.flashfile_references.length > 0) {
    const heading = document.createElement("h3");
    heading.textContent = "Referências declaradas no Flashfile XML";
    const note = document.createElement("p");
    note.textContent = "Metadados XML inventariados sem interpretar ou executar comandos. Presença significa apenas correspondência exata com uma entrada não-diretório do ZIP.";
    const table = document.createElement("table");
    const header = document.createElement("tr");
    for (const label of ["Elemento", "Operação declarada", "Partição", "Arquivo", "Disponibilidade"]) {
      const cell = document.createElement("th");
      cell.scope = "col";
      cell.textContent = label;
      header.append(cell);
    }
    const thead = document.createElement("thead");
    thead.append(header);
    const tbody = document.createElement("tbody");
    for (const reference of report.flashfile_references) {
      const row = document.createElement("tr");
      const values = [reference.element, reference.operation ?? "—", reference.partition ?? "—", reference.file ?? "—",
        reference.file_present === true ? "Presente" : reference.file_present === false ? "Ausente" : "Sem arquivo"];
      for (const value of values) {
        const cell = document.createElement("td");
        cell.textContent = String(value);
        row.append(cell);
      }
      tbody.append(row);
    }
    table.append(thead, tbody);
    content.push(heading, note, table);
  }
  if (Array.isArray(report.scatter_file_references) && report.scatter_file_references.length > 0) {
    const heading = document.createElement("h3");
    heading.textContent = "Vínculo entre partições e imagens";
    const note = document.createElement("p");
    note.textContent = "Correspondência exata com entradas não-diretório do ZIP. Uma imagem pode ser compartilhada por várias partições; isso é informativo, não um erro automático.";
    const table = document.createElement("table");
    const header = document.createElement("tr");
    for (const label of ["Partição", "Arquivo no ZIP", "Disponibilidade", "Referências"]) {
      const cell = document.createElement("th");
      cell.scope = "col";
      cell.textContent = label;
      header.append(cell);
    }
    const thead = document.createElement("thead");
    thead.append(header);
    const tbody = document.createElement("tbody");
    for (const reference of report.scatter_file_references) {
      const row = document.createElement("tr");
      const values = [
        reference.partition_name,
        reference.file_name,
        reference.present ? "Presente" : "Ausente",
        reference.referenced_by_partitions > 1
          ? `Compartilhada por ${reference.referenced_by_partitions} partições`
          : "Referência única"
      ];
      for (const value of values) {
        const cell = document.createElement("td");
        cell.textContent = String(value);
        row.append(cell);
      }
      tbody.append(row);
    }
    table.append(thead, tbody);
    content.push(heading, note, table);
  }
  firmwareResult.replaceChildren(...content);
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
        ["Blocos DONT_CARE", entry.dont_care_blocks?.toLocaleString("pt-BR") ?? "—"],
        ["Chunks CRC32 validados", entry.crc32_chunks_validated?.toLocaleString("pt-BR") ?? "0"],
        ["image_checksum", entry.image_checksum == null ? "—" : `0x${Number(entry.image_checksum).toString(16).padStart(8, "0")}`],
        ["Status do image_checksum", entry.image_checksum_status === "valid" ? "Validado" : entry.image_checksum_status === "not_provided" ? "Não fornecido (zero)" : entry.image_checksum_status ?? "Não aplicável"]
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

const artifactPath = document.querySelector("#artifact-path");
const artifactResult = document.querySelector("#artifact-result");
const selectArtifactButton = document.querySelector("#select-artifact");
const inspectArtifactButton = document.querySelector("#inspect-artifact");
const inspectDaContainerButton = document.querySelector("#inspect-da-container");
const daContainerResult = document.querySelector("#da-container-result");

inspectDaContainerButton.addEventListener("click", async () => {
  if (!isTauri()) return showError(daContainerResult, "A análise estrutural está disponível no aplicativo desktop Tauri.");
  const path = artifactPath.value.trim();
  if (!path) return showError(daContainerResult, "Selecione primeiro um arquivo DA.");
  inspectDaContainerButton.disabled = true;
  daContainerResult.textContent = "Inspecionando estrutura DADA, tabela de seções e limites do arquivo…";
  try {
    const report = await invoke("inspect_da_container", { path });
    const rows = [
      ["Tamanho", formatBytes(report.file_size)],
      ["HWCODEs correspondentes", report.matched_hw_codes.map(code => `0x${code.toString(16).padStart(4, "0")}`).join(", ")],
      ["Entradas com HWCODE permitido", report.entries.length],
      ["Verificação criptográfica da assinatura", report.signature_validation],
      ["Compatibilidade do dispositivo", report.device_compatibility],
      ["Artefato executado", report.artifact_executed ? "Sim" : "Não"]
    ];
    for (const [index, entry] of report.entries.entries()) {
      rows.push([`Entrada ${index + 1}`, `offset 0x${entry.entry_offset.toString(16)} · HW 0x${entry.hw_code.toString(16)} · subcode 0x${entry.hw_sub_code.toString(16)} · ${entry.section_count} seções`]);
      for (const [sectionIndex, section] of entry.sections.entries()) {
        rows.push([`Seção ${sectionIndex + 1}`, `arquivo 0x${section.file_offset.toString(16)} · ${formatBytes(section.file_size)} · load 0x${section.load_address.toString(16)} · assinatura ${section.signature_size} bytes`]);
      }
    }
    const list = document.createElement("dl");
    for (const [label, value] of rows) {
      const term = document.createElement("dt");
      const detail = document.createElement("dd");
      term.textContent = label;
      detail.textContent = String(value);
      list.append(term, detail);
    }
    const note = document.createElement("p");
    note.className = "hint";
    note.textContent = "Estrutura DADA reconhecida e limites validados. Isto não verifica criptograficamente a assinatura, não comprova procedência ou compatibilidade completa e não realiza handshake, autenticação, upload ou gravação.";
    daContainerResult.replaceChildren(note, list);
    daContainerResult.dataset.state = "warning";
  } catch (error) {
    showError(daContainerResult, String(error));
  } finally {
    inspectDaContainerButton.disabled = false;
  }
});

selectArtifactButton.addEventListener("click", async () => {
  if (!isTauri()) return showError(artifactResult, "A seleção de arquivos está disponível no aplicativo desktop Tauri.");
  try {
    const selected = await open({ multiple: false, directory: false });
    if (typeof selected === "string") {
      artifactPath.value = selected;
      artifactResult.textContent = "Arquivo selecionado. A inspeção será somente leitura.";
      artifactResult.dataset.state = "idle";
    }
  } catch (error) {
    showError(artifactResult, `Não foi possível selecionar o arquivo: ${String(error)}`);
  }
});

inspectArtifactButton.addEventListener("click", async () => {
  if (!isTauri()) return showError(artifactResult, "A inspeção está disponível no aplicativo desktop Tauri.");
  const path = artifactPath.value.trim();
  if (!path) return showError(artifactResult, "Selecione primeiro um arquivo DA, payload ou Preloader.");
  inspectArtifactButton.disabled = true;
  artifactResult.textContent = "Calculando SHA-256 e lendo o cabeçalho em fluxo…";
  try {
    const report = await invoke("inspect_da_artifact", { path });
    const rows = [
      ["Tamanho", formatBytes(report.file_size)],
      ["Formato detectado", report.detected_format],
      ["Classificação", report.classification],
      ["Tipo de artefato", report.artifact_kind],
      ["SHA-256 (arquivo completo)", report.sha256],
      ["Escopo do hash", report.digest_scope === "entire_file" ? "Todos os bytes do arquivo" : "Escopo desconhecido"],
      ["Proveniência", report.provenance_status === "not_established" ? "Não estabelecida — origem não comprovada" : "Estado desconhecido"],
      ["Cabeçalho (hex)", report.header_hex || "Arquivo vazio"],
      ["Marcadores de plataforma", report.platform_markers.length ? report.platform_markers.join(", ") : "Nenhum marcador reconhecido"],
      ["Offsets dos marcadores", report.marker_offsets.length ? report.marker_offsets.map(({ marker, offset }) => `${marker} @ 0x${offset.toString(16)}`).join(", ") : "Nenhum offset disponível"],
      ["Compatibilidade", report.compatibility],
      ["Validação estrutural", report.structural_validation === "not_performed" ? "Não executada — inspeção estática" : "Estado desconhecido"],
      ["HWCODE verificado", report.hwcode_verified ? "Sim" : "Não — não verificado"],
      ["Compatibilidade com XT2055-2 verificada", report.device_compatibility_verified ? "Sim" : "Não — não verificada"],
      ["Autorização de serviço verificada", report.service_authorization_verified ? "Sim" : "Não — não verificada"],
      ["Artefato executado", report.artifact_executed ? "Sim" : "Não — inspeção estática apenas"]
    ];
    const list = document.createElement("dl");
    for (const [label, value] of rows) {
      const term = document.createElement("dt");
      const detail = document.createElement("dd");
      term.textContent = label;
      detail.textContent = String(value);
      list.append(term, detail);
    }
    const boundary = document.createElement("p");
    boundary.className = "hint";
    boundary.textContent = "Inspeção estática concluída. Formato e marcadores são apenas indícios: este relatório não valida a estrutura de um DA, não confirma HWCODE ou compatibilidade com XT2055-2 e não comprova autorização de serviço.";
    artifactResult.replaceChildren(boundary, list);
    artifactResult.dataset.state = "warning";
  } catch (error) {
    showError(artifactResult, String(error));
  } finally {
    inspectArtifactButton.disabled = false;
  }
});
