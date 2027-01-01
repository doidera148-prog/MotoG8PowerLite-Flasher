# DA MediaTek para Motorola XT2055 — evidências e proveniência

## Estado

**Há um candidato DA público fornecido e inspecionado offline; outros candidatos comerciais seguem sem obtenção/verificação. Nenhum DA está validado para uso no XT2055-2.**

O arquivo procurado aparece em listas do Infinity CM2MT2 e em uma coleção de DA MediaTek de terceiros:

- Nome de pacote CM2MT2: `Moto/XT2055/MTK_AllInOne_DA_20191202.1608_476168.bin`
- Nome encontrado em log de sessão Infinity: `MTK_AllInOne_DA_20191202.7edc4db6.bin`
- Nome na coleção ONFIX: `Moto/XT2055/MTK_AllInOne_DA_20191202.7edc4db6.bin`

Os sufixos `476168` e `7edc4db6` não devem ser tratados como equivalentes sem baixar os arquivos e comparar SHA-256 e tamanho. O segundo parece um identificador/hash no nome, mas o algoritmo e a relação entre os nomes não foram confirmados.

## Evidências públicas

### 1. Lista do Infinity CM2MT2

As listas públicas de versões CM2MT2 v2.36/v2.37 incluem:

```text
Moto/XT2055/MTK_AllInOne_DA_20191202.1608_476168.bin
```

Referências:
- https://forum.gsmhosting.com/vbb/f296/infinity-chinese-miracle-2-cm2mt2-v2-36-general-improvements-fixes-3079284/index4.html
- https://forum.gsmhosting.com/vbb/f296/infinity-chinese-miracle-2-cm2mt2-v2-37-general-improvements-fixes-3081931-print/index2.html

### 2. Log Infinity com caminho do arquivo renomeado

Um log de operação identifica MT6765, HWCODE `0x0766`, código de chip Cervino e seleção automática `moto: XT2055`. O log registra o caminho do agente:

```text
C:\InfinityBox\CM2MT2\boot\moto\XT2055\
MTK_AllInOne_DA_20191202.7edc4db6.bin
```

Referência:
- https://forum.gsmhosting.com/vbb/f296/successfully-unlocked-repaired-phones-infinity-box-725574-print/index5071.html

Esse log associa o arquivo à família XT2055 e à seleção de agente da ferramenta. Ele não fornece hash SHA-256 do binário.

### 3. Coleção ONFIX que lista o arquivo exato

A página da coleção **DA FILES MTK 2023** informa o arquivo compactado `DA FILES MTK 2023 bexa.rar`, tamanho anunciado de 1,01 GB e lista explicitamente os seguintes componentes:

```text
Moto/XT2055/auth_sv5.auth
Moto/XT2055/MT6765_Android_scatter.txt
Moto/XT2055/MTK_AllInOne_DA_20191129.e397c16a.bin
Moto/XT2055/MTK_AllInOne_DA_20191202.7edc4db6.bin
Moto/XT2055/preloader_blackjack_64.bin
```

Página de referência:
- https://onfix.cn/course/4665

A página indica o item de download:
- https://onfix.cn/course/4666

O conteúdo está atrás de acesso comercial. Nenhum arquivo foi obtido desta coleção.

### 4. Segundo DA listado para XT2055

A mesma coleção ONFIX também lista um segundo candidato, mais antigo:

```text
Moto/XT2055/MTK_AllInOne_DA_20191129.e397c16a.bin
```

A listagem coloca os dois DAs, o Preloader `preloader_blackjack_64.bin`, o Scatter e `auth_sv5.auth` sob o diretório XT2055. Isso comprova associação documental do conjunto à família do aparelho, mas não permite concluir qual DA foi usado em cada sessão nem se os dois têm a mesma estrutura/compatibilidade.

### 5. Preloader público separado do DA

O repositório público MTKClient contém um arquivo chamado `preloader_blackjack_64.bin` em:

- https://github.com/bkerler/mtkclient/blob/main/mtkclient/Loader/Preloader/preloader_blackjack_64.bin

É um **Preloader**, não um Download Agent. Sua existência fornece uma referência pública para inventário e comparação offline, mas não autentica nem substitui o DA XT2055. O arquivo não foi copiado para este projeto.

### 6. Espelho AndroidFileHost — não verificado quanto ao conteúdo

Foi localizado um pacote chamado `DA FILES MTK November 2023.zip`, anunciado com 2,1 GB e MD5 `204b4a4323aacd7df716331ec74b7e70`:

- https://androidfilehost.com/?fid=16385555061192796535

A página exige sessão para iniciar o download. Não foi possível inspecionar o conteúdo interno nem confirmar que contém o DA XT2055. Não o tratar como espelho verificado da coleção ONFIX.

### 7. Evidência separada de sessão no XT2055-2

Um registro de serviço publicado para XT2055-2 mostra:
- MT6765 / HWCODE `0x0766`;
- Secure Boot ativo, SLA desativado e DA Auth ativo;
- arquivo reportado genericamente como `MTK_AllInOne_DA.bin`;
- conexão ao Download Agent e leitura da tabela de partições eMMC.

Referência:
- https://forum.gsmhosting.com/vbb/f970/post-here-all-successfully-repaired-phones-ultimate-multi-tool-3307413-print/index512.html

O log não identifica o hash nem a versão do DA. Portanto, **não prova que o binário `7edc4db6` ou `476168` foi o utilizado nessa sessão XT2055-2**.

## Evidência adicional de fluxo BROM no XT2055-2

Um registro público de serviço para XT2055-2 informa MT6765/HWCODE `0x0766`, Secure Boot ativo, SLA desativado e DA Auth ativo. O texto registra carregamento do Download Agent, envio/inicialização do Preloader e etapas de sincronização até conexão ao DA. É evidência de que uma ferramenta de serviço estabeleceu uma sessão DA no modelo; não identifica o arquivo por hash e não demonstra que o DA listado pela ONFIX foi o utilizado.

Referência:
- https://forum.gsmhosting.com/vbb/f1110/motorola-xt2055-2-frp-solution-3026038/

## Tentativas de obtenção nesta investigação

- Endpoint direto do backup ClanCells XT2055-2: transferência falhou. Esse backup é firmware/dump, não o pacote DA confirmado.
- Pacote AndroidFileHost de 2,1 GB: a página apresenta o botão de download, mas informa explicitamente que é necessário estar autenticado. O conteúdo do ZIP não foi obtido nem inspecionado.
- Coleção ONFIX 1,01 GB: conteúdo listado, mas download sujeito ao acesso comercial do site.

Nenhuma autenticação, paywall ou controle de acesso foi contornado.

## Regras para o projeto

1. Manter ambos os DAs como **candidatos de proveniência**, não como loaders validados para XT2055-2.
2. Não embutir nem distribuir os binários proprietários do CM2MT2 ou de coleções comerciais.
3. Não inferir que o arquivo `auth_sv5.auth` seja autorização válida para uma sessão específica; sua presença na mesma pasta não comprova validade, titularidade ou compatibilidade.
4. Não enviar DA, AUTH, preloader ou comandos de gravação ao telefone durante inspeção offline.
5. Ao obter legalmente os binários, registrar tamanho, SHA-256, cabeçalho, marcadores e comparação entre os candidatos `20191129.e397c16a`, `20191202.7edc4db6` e a variante nomeada `20191202.1608_476168`. Nenhuma equivalência pode ser declarada sem comparação byte a byte/hash.
6. A classificação no inspector deve dizer `DA candidate — unverified` até haver identificação estrutural e evidência de compatibilidade independente. Mesmo uma correspondência estrutural não prova aceitação/autorização pelo dispositivo.

## Próxima etapa

Obter legalmente o pacote CM2MT2/DA FILES MTK e extrair somente o artefato para análise offline. Se o arquivo for fornecido, comparar seus hashes e propriedades com qualquer DA do firmware oficial. Não implementar bypass SLA/DAA/SBC nem inferir autorização de flash a partir do nome do arquivo.


## Classificação no inspetor offline

O inspetor agora expõe `artifact_kind` separado da detecção de formato binário:

- `download_agent_candidate_unverified`: marcador textual associado a DA; não valida estrutura, versão, HWCODE nem autorização.
- `mediatek_scatter_candidate`: exige simultaneamente os marcadores textuais `- general:` e `partition_index:`. É uma heurística de identificação, não um parser completo de Scatter.
- `authorization_file_candidate_unverified`: extensão `.auth`; não verifica assinatura, conteúdo criptográfico, validade, titularidade ou compatibilidade.
- `preloader_candidate_unverified`: marcador textual `Preloader`; não identifica uma imagem Preloader com certeza.
- `unknown_artifact`: nenhum dos critérios anteriores foi satisfeito.

A prioridade é DA, Scatter, AUTH e Preloader, nessa ordem. O campo antigo `classification` continua descrevendo a classe geral do conteúdo; `artifact_kind` descreve o papel provável do artefato. Ambos são somente informativos. Nenhum resultado habilita transporte BROM, envio de DA ou gravação.


## 8. DA público identificado para XT2055 — análise estática concluída

Foi fornecido ao projeto o arquivo `MT6765_moto_xt2055.bin`, localizado no repositório público `lazaro-jesus/mtk-assets` em `da/MT6765_moto_xt2055.bin`:

- Referência: https://github.com/lazaro-jesus/mtk-assets/blob/main/da/MT6765_moto_xt2055.bin
- SHA-256 observado localmente: `ff49d868352ca50652f45283ce2e0943ea51adfd98873c3d9da32bb5d4244c68`
- MD5 observado localmente: `c36881392aa19823ef8fda7da3ce01ae`
- Tamanho: 529.152 bytes
- Cabeçalho textual: `MTK_DOWNLOAD_AGENT`
- Identificação textual interna: `MTK_AllInOne_DA_v3.3001.2019/12/02.16:08_476168`
- Correspondência de identidade: o identificador interno confirma que este é o candidato CM2MT2 listado como `MTK_AllInOne_DA_20191202.1608_476168.bin`; não é necessário inferir essa correspondência apenas pelo nome externo.
- O arquivo `MTK_AllInOne_DA_20191202.7edc4db6.bin` continua sendo um artefato distinto ainda não obtido. Não há evidência de equivalência byte a byte entre as duas variantes.

O parser DADA encontrou uma entrada no offset decimal 108 (`0x6c`):

| Campo | Valor observado |
| --- | --- |
| HWCODE DADA | `0x6765` |
| Subcode | `0x8A00` |
| Quantidade de seções | 3 |
| Seção 1 | offset 14.188; tamanho 624; load `0x50000000`; assinatura 0 |
| Seção 2 | offset 14.812; tamanho 216.984; load `0x00200000`; assinatura 216.728 |
| Seção 3 | offset 231.796; tamanho 297.356; load `0x40000000`; assinatura 297.100 |

As três faixas de payload são contíguas e terminam exatamente no fim do arquivo; não há lacunas nem sobreposição entre elas. O teste `parses_xt2055_da_observed_layout_fixture` fixa esses metadados em uma fixture sintética, sem redistribuir o binário de terceiros.

### Interpretação e limites

- O nome e a localização no repositório associam o arquivo à família XT2055; não identificam explicitamente a variante XT2055-2.
- O HWCODE DADA `0x6765` coincide com o mapeamento comunitário já documentado para o HWCODE físico `0x0766`; isso é compatibilidade de identificador, não validação do dispositivo.
- A estrutura DADA e os limites das seções foram analisados offline. A assinatura criptográfica não foi verificada.
- A proveniência do arquivo foi corroborada pelo hash publicado no repositório, mas licença/termos de redistribuição e aprovação Motorola não foram estabelecidos.
- O DA não foi executado, enviado ao aparelho ou usado para iniciar sessão BROM.
- Não há evidência que permita afirmar que este DA é o mesmo arquivo usado em qualquer log comercial de reparo XT2055-2.

**Classificação atual:** candidato DA público para XT2055, estruturalmente inspecionado; compatibilidade XT2055-2, aprovação Motorola, autorização de serviço e aceitação pelo Secure Boot permanecem não verificadas.


## 9. Preloader público blackjack_64 — hash e correlação com XT2055-2

Foi localizada uma referência pública para `preloader_blackjack_64.bin` com os seguintes metadados publicados:

- SHA-256: `57606664213ce6111829ee5ffbd9d521ad7a58fc6f260a7593779ac4fc796ad9`
- Tamanho reportado: 1.712 bytes.
- Caminho de referência no MTKClient: `mtkclient/Loader/Preloader/preloader_blackjack_64.bin`.

Fontes:
- Repositório MTKClient: https://github.com/bkerler/mtkclient/blob/main/mtkclient/Loader/Preloader/preloader_blackjack_64.bin
- Inventário independente de hash: https://tria.ge/250923-s5rf6acn2v/static1

Um registro público de serviço para XT2055-2 identifica o mesmo nome de Preloader, MT6765/HWCODE `0x0766`, product `blackjack_64` e build `QODS30.163-7-32`. O log relata inicialização de DA e leitura de partições em uma ferramenta comercial:
- https://forum.gsmhosting.com/vbb/f970/post-here-all-successfully-repaired-phones-ultimate-multi-tool-3307413-print/index512.html

Outro registro XT2055-2 relata o mesmo Preloader e build, mas usa ferramenta/fluxo diferente e inclui uma alegação de bypass de autenticação. Essa alegação não é reproduzida nem tratada como procedimento:
- https://hostingunlock.com/threads/frp-moto-g8-power-lite-xt2055-2-cuenta-google-nueva-seguridad-unlockto.73729/

### Limites da correlação

- O hash publicado identifica uma referência do Preloader, mas o binário não foi obtido neste trabalho nem comparado byte a byte com o Preloader dentro do ZIP `QODS30.163-7-32`.
- Os logs associam o nome do Preloader ao modelo/build; não publicam o hash do arquivo efetivamente carregado.
- A presença do Preloader no mesmo diretório de um DA em coleções comerciais não prova que ambos sejam um par validado.
- Um log de outro XT2055 registra falha ao gravar `preloader_blackjack_64.bin`; isso não deve ser generalizado para XT2055-2, mas é evidência contra qualquer suposição de que o nome do arquivo torne uma gravação segura: https://forum.gsmhosting.com/vbb/f970/motorola-xt2055-1-flash-failed-moto-g8-lite-red-state-3109222/
- Nenhum Preloader foi executado, enviado ou gravado pelo projeto.

**Classificação:** referência pública de Preloader para `blackjack_64`, com hash publicado e correlação comunitária com XT2055-2 / build `QODS30.163-7-32`; identidade byte a byte com o payload do firmware local e segurança de gravação permanecem não verificadas.
