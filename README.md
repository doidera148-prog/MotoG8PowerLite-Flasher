# Moto G8 Power Lite Flasher

Aplicativo Linux distribuído como pacote Debian, usando **a interface gráfica original do MTKClient** (Qt/PySide6) como interface principal. A interface Tauri/Vanilla JS anterior foi removida.

## Origem e versão do motor

- Projeto upstream: https://github.com/bkerler/mtkclient
- Submódulo: `vendor/mtkclient`
- Revisão fixada: `f591dcffa90684ea6e6973c373dd06a8a0a5c640`
- Versão: MTKClient 2.1.4
- Licença: GPL-3.0

O pacote instala o MTKClient e suas dependências Python (incluindo PySide6) isolados em `/opt/moto-g8-power-lite-flasher/python`. O executável `/usr/bin/mtkclient-gui` e o atalho do menu iniciam `mtkclient.mtk_gui:main` diretamente.

## Compilar no Debian 13

Clone incluindo o submódulo:

```sh
git clone --recurse-submodules https://github.com/doidera148-prog/MotoG8PowerLite-Flasher.git
cd MotoG8PowerLite-Flasher
bash scripts/build-deb.sh
```

O pacote será gerado em `dist/`.

## Observações importantes

- A GUI upstream inicia seu próprio fluxo de detecção/conexão ao abrir. Não é apenas uma tela passiva.
- A disponibilidade de uma função na GUI upstream não comprova compatibilidade com o Motorola XT2055-2 ou com uma revisão específica da placa.
- Não há alegação de teste físico no XT2055-2 até que esse teste seja executado.
- Regras udev e permissões USB podem ser necessárias; consulte `vendor/mtkclient/README-INSTALL.md`.

## Licença

O código e os recursos do MTKClient são fornecidos sob GPL-3.0. O pacote preserva a licença upstream em `/usr/share/doc/moto-g8-power-lite-flasher/LICENSE`.
