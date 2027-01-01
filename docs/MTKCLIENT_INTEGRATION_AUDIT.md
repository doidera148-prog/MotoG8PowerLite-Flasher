# Auditoria de integração do MTKClient

## Resultado da auditoria da revisão fixada

- Upstream: https://github.com/bkerler/mtkclient
- Revisão: `f591dcffa90684ea6e6973c373dd06a8a0a5c640`
- Versão declarada em `pyproject.toml`: 2.1.4
- Licença: GPL-3.0
- Entry points publicados: `mtk`, `stage2`, `da_parser`, `brom_to_offs` e GUI `mtk_gui`.
- Dependências declaradas incluem PyUSB, PyCryptodome, Colorama, PySide6, PySerial e mfusepy.
- O upstream documenta diferenças de instalação entre Linux, Windows e macOS; Windows requer driver MediaTek e UsbDk conforme o README upstream.

## Achados que afetam a integração

1. O motor não é uma biblioteca Rust: é uma aplicação Python empacotável via PEP 517/Hatchling.
2. O submódulo é a escolha correta para manter o upstream integral e sua autoria; não copiar arquivos soltos nem manter forks locais sem necessidade.
3. A GUI original é PySide6. O projeto pode manter Tauri como shell, mas não deve iniciar uma segunda GUI Qt dentro da janela Tauri.
4. O upstream expõe operações de leitura, escrita, erase, acesso à memória, payloads e rotinas de exploração. A existência dessas funções no motor não significa que todas devam ser expostas pela UI.
5. A documentação upstream inclui exemplos de bypass de SLA/DAA/SBC e exploração. O aplicativo não deve automatizar nem expor esses caminhos.
6. A compatibilidade do MTKClient com a família MT6765 não demonstra, isoladamente, compatibilidade com o XT2055-2, sua revisão de placa, preloader ou firmware.

## Contrato de integração

- Manter o MTKClient imutável como submódulo em uma revisão auditada.
- Instalar em ambiente virtual isolado, usando o `pyproject.toml` upstream; não misturar dependências Python com o runtime Rust.
- Tauri deve falar com um adaptador local de escopo estreito, usando mensagens estruturadas, timeouts, cancelamento e logs redigidos.
- Não aceitar comandos arbitrários do frontend, shell strings ou nomes de operações sem enumeração.
- A primeira integração funcional deve limitar-se a inventário de versão/dependências e diagnóstico USB passivo. Nenhum comando do motor que faça handshake, carregue DA/payload, acesse memória ou altere o dispositivo será invocado automaticamente.
- Qualquer operação futura que altere dados exige validação específica do aparelho/firmware, confirmação explícita e salvaguardas separadas.

## Validação automatizada

O workflow `.github/workflows/mtkclient-upstream.yml` verifica que o submódulo foi inicializado na revisão exata, que a licença está presente e que os fontes Python compilam sintaticamente. Isso não equivale a executar o motor, validar dependências nativas ou provar compatibilidade física.
