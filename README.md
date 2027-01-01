# MotoG8PowerLite-Flasher

Aplicativo de manutenção para o Motorola Moto G8 Power Lite (XT2055-2 / MT6765), construído sobre o **MTKClient upstream**.

## Motor

O MTKClient é incorporado integralmente como submódulo Git em `vendor/mtkclient`, sem copiar ou reimplementar seus protocolos. A revisão está fixada em:

- Repositório: https://github.com/bkerler/mtkclient
- Commit: `f591dcffa90684ea6e6973c373dd06a8a0a5c640`
- Licença upstream: GNU GPL-3.0

## Obter o código

Clone incluindo o submódulo:

```sh
git clone --recurse-submodules https://github.com/doidera148-prog/MotoG8PowerLite-Flasher.git
```

Se o repositório já foi clonado:

```sh
git submodule update --init --recursive
```

Para conferir a revisão exata:

```sh
git -C vendor/mtkclient rev-parse HEAD
```

## Direção da arquitetura

- MTKClient permanece como motor upstream completo; não manter uma segunda implementação de BROM, Preloader, DA, scatter ou parsers.
- A interface gráfica será uma camada separada, com integração por adaptador/processo e protocolo IPC tipado.
- Dependências Python e drivers serão tratados conforme os requisitos upstream.
- A compatibilidade específica com XT2055-2/MT6765 será validada separadamente; suporte genérico a MT6765 não é prova de compatibilidade com esse modelo.
- Operações que alteram o dispositivo exigem validação explícita de modelo, firmware, partições e autorização. Não serão executadas automaticamente pela interface.

## Licenças

O MTKClient é GPL-3.0. Seu código, avisos de copyright e licença permanecem no submódulo upstream. Distribuições que incluam ou combinem o motor devem cumprir as obrigações da GPL-3.0.
