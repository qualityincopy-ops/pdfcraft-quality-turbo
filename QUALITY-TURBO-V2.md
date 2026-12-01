# PdfCraft Quality Turbo V2 — experimental

Sobre a V1, esta edição aumenta o orçamento estimado de trabalho de 1536 MiB para 6144 MiB (256–6144 configuráveis), paraleliza a compressão Flate de blocos de imagens em até quatro workers e codifica em um canal as páginas rasterizadas em cinza sem ICC. As dimensões, resolução, pixels, ordem, máscaras e regras originais de divisão em blocos são mantidos. A decodificação das imagens e o orçamento de segurança da biblioteca continuam seriais; a preparação completa do PDF ainda antecede o envio. O backend externo craft-print continua original.

## Windows / 12 GB
- Abra o exe normalmente para usar o orçamento padrão de 6 GiB (estimativa de concorrência, não reserva ou limite de RAM). Reduza com `PDFCRAFT_TURBO_WORK_MB` se o Windows paginar.
- Opcional: no PowerShell, execute `powershell -NoProfile -File .\Quality-Turbo.ps1` para ajustar o orçamento à RAM livre no início, reservando 2 GiB. Não é monitoramento contínuo. O sistema pode bloquear scripts conforme sua política; nesse caso use o exe normalmente ou configure a variável manualmente.
- Somente após conferir que a fila PCL imprime em cinza corretamente: `powershell -NoProfile -File .\Quality-Turbo.ps1 -DriverGray`. Esse modo experimental evita a conversão prévia de cor do PDF e delega ao driver; marque cinza no diálogo de impressão. Pode alterar tonalidades e é inadequado para drivers sem suporte. Para voltar, abra normalmente sem a variável `PDFCRAFT_TURBO_DRIVER_GRAY=1`. Nenhuma alteração de driver é feita pelo script.

## GitHub Actions
Extraia este ZIP na raiz do fork, incluindo `.github`. Faça commit e push. Execute Quality Turbo Windows x64 em Actions. O workflow testa rasterização, transparência e tiling e compila em Release. Baixe o artifact. O script é opcional; se os arquivos vierem em subpastas, coloque o exe ao lado do script.

## Teste real
Arquivo de referência (não distribuído): A Missa Parte Por Parte.pdf, 94 páginas, 28.196.636 bytes, imagens JPEG a 300 ppi e máscaras CCITT a 600 ppi. Compare original, V1, V2 normal e V2 DriverGray usando a mesma seleção, escala, duplex, resolução e fila. Primeiro teste páginas 1–4, depois todas. Registre tempo até primeira e última folha, CPU/RAM e aparência das letras e tons. Não confunda fim do envio à fila com término da impressão física.

Código não compilado neste ambiente. Não há benchmark real nem garantia de ganho; o workflow deve validar a compilação e os testes antes do uso. Não há cache integral de 6 GB, envio direto de PDF, nem alteração interna do motor XPS. Não substitua a versão de produção antes de comparar.
