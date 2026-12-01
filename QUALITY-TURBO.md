# PdfCraft Quality Turbo — experimental, Windows x64

Base: ZIP original fornecido pelo usuário. Código modificado, não compilado nesta máquina.

## Compilar
No seu fork, crie uma branch `quality-turbo`. Extraia o ZIP de alterações sobre a raiz do clone, preservando `.github`. Faça commit e push. Em Actions > Quality Turbo Windows x64 > Run workflow, escolha a branch. O workflow instala Rust 1.95, busca traduções na revisão original, executa testes de impressão e compila o executável Release. Baixe o artifact `PdfCraft-Quality-Turbo-Windows-x64`. Não é MSI nem binário assinado. Se o workflow não aparecer, ele precisa existir também na branch padrão. Não substitua sua instalação de produção antes de testar.

## Alterações
- Visualização: até quatro workers por documento, em vez de três no i5 de quatro núcleos; cache de texto de 24 para 64 páginas.
- Print as Image: até quatro renderizadores independentes, preservando sequência, resolução e regras de impressão; ICC personalizado permanece serial. Seleção de páginas repetidas com HashMap.
- Transparência GDI: prepara lotes de páginas em paralelo, mantendo orçamento original de 512 MiB para imagens incorporadas; gravação do PDF em ordem, fallback serial quando não houver resultado.
- Exportação de imagens: até quatro cores, mantém limite original de 1 GiB para estimativas de rasters.
- Log `Quality Turbo`: tempos de composição, preparação do spool e envio à fila. Não mede término físico da impressão.
- Não modifica a biblioteca externa craft-print, drivers, protocolo de rede, resolução ou regras de segurança. Não envia PDF bruto a uma fila PCL. O backend Windows permanece XPS e suas correções de fontes e transparência continuam ativas.

## Controle experimental de recursos
`PDFCRAFT_TURBO_THREADS` (1–4, padrão 4) e `PDFCRAFT_TURBO_WORK_MB` (256–3072, padrão 1536) são variáveis de ambiente lidas pelo código. O orçamento é uma estimativa para determinar concorrência, não um limite de RSS, cache de 6 GB ou leitura de RAM livre. Outros buffers, documentos e spool usam memória adicional. Teste com 4 workers primeiro; caso ocorra paginação excessiva, reduza para 2. No PowerShell, para testar serial: `$env:PDFCRAFT_TURBO_THREADS='1'; .\pdfcraft.exe`.

## Comparação
Imprima o mesmo PDF na versão original e na Turbo, mesma fila, resolução, número de cópias e duplex. Compare tempo até primeira folha, tempo até última folha e RAM/CPU no Gerenciador de Tarefas. Compare também a aparência, sobretudo fontes, transparência e frente/verso. Use logs para distinguir composição, preparação e envio. Não há ganho medido ainda. Em PDFs vetoriais sem transparência, o ganho pode ser pequeno porque o backend externo de impressão permanece inalterado.
