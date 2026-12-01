# Quality Turbo V12 — proteção das cópias

Base: V11. A proteção no host de diálogos restaura a quantidade anterior se a interface compartilhada alterar cópias durante um passe de rolagem ou arraste sem digitação/colagem, antes de print_pass. O scroll não é consumido pela proteção. O campo numérico da dependência externa continua sendo o original; não foi substituído por TextEdit. A proteção não altera as propriedades do driver, duplex, agrupamento, temas ou cache.

O workflow inclui um teste unitário da política de entrada. Não é um teste de interface real. Compilação e validação no Windows pendentes. Testar clique, digitação, scroll sobre e fora de Cópias, arraste e impressão de 10 cópias duplex. A rolagem sobre o campo pode continuar sendo absorvida pelo widget externo.
