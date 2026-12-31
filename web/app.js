const invoke = window.__TAURI__?.core?.invoke;

const refreshButton = document.querySelector("#refresh-devices");
const inspectButton = document.querySelector("#inspect-firmware");
const deviceState = document.querySelector("#device-state");
const firmwarePath = document.querySelector("#firmware-path");
const firmwareResult = document.querySelector("#firmware-result");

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
  if (!invoke) return showError(deviceState, "A interface precisa ser iniciada pelo aplicativo desktop Tauri.");
  refreshButton.disabled = true;
  deviceState.textContent = "Consultando ADB e Fastboot…";
  try {
    const report = await invoke("discover_devices");
    const lines = [];
    if (report.adb_error) lines.push(`ADB: ${report.adb_error}`);
    else lines.push(`ADB: ${report.adb_devices.length ? report.adb_devices.join(" · ") : "nenhum dispositivo"}`);
    if (report.fastboot_error) lines.push(`Fastboot: ${report.fastboot_error}`);
    else lines.push(`Fastboot: ${report.fastboot_devices} dispositivo(s)`);
    deviceState.textContent = lines.join("\n");
  } catch (error) {
    showError(deviceState, String(error));
  } finally {
    refreshButton.disabled = false;
  }
});

inspectButton.addEventListener("click", async () => {
  if (!invoke) return showError(firmwareResult, "A inspeção local está disponível no aplicativo desktop Tauri.");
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
