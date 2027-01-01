import { invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";

const $ = (id) => document.getElementById(id);
function log(message) {
  const el = $("log");
  const stamp = new Date().toLocaleTimeString("pt-BR");
  el.textContent += `\n[${stamp}] ${message}`;
  el.scrollTop = el.scrollHeight;
}
function errorText(error) { return error instanceof Error ? error.message : String(error); }
function escapeHtml(value) {
  return String(value).replace(/[&<>"']/g, c => ({"&":"&amp;","<":"&lt;",">":"&gt;",'"':"&quot;","'":"&#39;"}[c]));
}

async function refreshUsb() {
  $("devices").textContent = "Consultando barramento USB…";
  try {
    const devices = await invoke("list_usb_devices");
    if (!devices.length) {
      $("devices").textContent = "Nenhum dispositivo USB encontrado.";
      $("connection-status").innerHTML = "<i></i><span>Nenhum dispositivo identificado</span>";
    } else {
      $("devices").innerHTML = devices.map(d => {
        const name = [d.manufacturer, d.product].filter(Boolean).join(" ");
        return `<div class="device"><strong>${escapeHtml(name || "Dispositivo USB")}</strong><small>${escapeHtml(d.bus_path)} · VID:PID ${escapeHtml(d.vendor_id)}:${escapeHtml(d.product_id)}</small></div>`;
      }).join("");
      const mtk = devices.some(d => ["0e8d","22d9"].includes(d.vendor_id));
      $("connection-status").innerHTML = mtk ? "<i style='background:#e9bd62'></i><span>Dispositivo MediaTek detectado · modo ainda não confirmado</span>" : "<i></i><span>USB detectado · alvo MTK não confirmado</span>";
    }
    log(`Leitura USB concluída: ${devices.length} dispositivo(s). Nenhuma interface foi aberta.`);
  } catch (e) {
    $("devices").textContent = errorText(e);
    log(`Falha na leitura USB: ${errorText(e)}`);
  }
}
async function runDoctor() {
  $("doctor").textContent = "Verificando instalação…";
  try {
    const result = await invoke("run_doctor");
    if (result.adapter_json) {
      const d = result.adapter_json;
      const missing = d.missing_dependencies || [];
      $("doctor").innerHTML = `<div class="${d.version_matches && !missing.length ? "ok" : "warn"}">${d.version_matches ? "MTKClient " + escapeHtml(d.installed_upstream_version) : "Versão MTKClient ausente ou divergente"}</div><small>Dependências ausentes: ${missing.length ? escapeHtml(missing.join(", ")) : "nenhuma"}</small><small>Verificação sem comunicação com o aparelho.</small>`;
      log(`Diagnóstico MTKClient: versão ${d.installed_upstream_version || "não instalada"}; dependências ausentes: ${missing.length}.`);
    } else {
      $("doctor").textContent = result.output || "MTKClient não está instalado no ambiente do aplicativo.";
      log("Diagnóstico não encontrou a distribuição MTKClient.");
    }
  } catch (e) { $("doctor").textContent = errorText(e); log(errorText(e)); }
}
async function selectFirmware() {
  const selected = await open({
    multiple: false,
    filters: [{ name: "Firmware / arquivos de pacote", extensions: ["zip", "bin", "img", "xml", "txt", "scatter"] }]
  });
  if (!selected || Array.isArray(selected)) return;
  $("firmware").textContent = "Calculando SHA-256…";
  try {
    const info = await invoke("inspect_firmware", { path: selected });
    const fileName = selected.split(/[\\/]/).pop();
    $("firmware").innerHTML = `<strong>${escapeHtml(fileName)}</strong><small>${info.size_bytes.toLocaleString("pt-BR")} bytes · SHA-256</small><small style="overflow-wrap:anywhere">${escapeHtml(info.sha256)}</small><p class="warn">${escapeHtml(info.warning)}</p>`;
    log(`Firmware inspecionado: ${fileName}; SHA-256 calculado.`);
  } catch (e) {
    $("firmware").textContent = "Não foi possível acessar o arquivo. " + errorText(e);
    log("Falha ao inspecionar firmware: " + errorText(e));
  }
}
$("refresh-usb").addEventListener("click", refreshUsb);
$("run-doctor").addEventListener("click", runDoctor);
$("firmware-file").addEventListener("click", (event) => { event.preventDefault(); selectFirmware(); });
invoke("app_info").then(info => { $("version").textContent = "v" + info.version + " · DEB"; }).catch(() => {});
refreshUsb();
