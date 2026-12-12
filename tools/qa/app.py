"""Ciclo de vida do Orion de teste: app visível, login, encerramento."""

import perfil
from qa_lib import A, atalho, digitar, encerrar, esperar_janela, foco, iniciar, janela_existe


class Orion:
    def __init__(self, ctx, tag="geral", com_senha=True):
        self.ctx, self.tag, self.com_senha = ctx, tag, com_senha
        self.env = perfil.ambiente(ctx["chaves"], tag)
        self.app = None

    def abrir(self):
        if self.com_senha:
            perfil.definir_senha(self.env, self.ctx["orion"])
        # `orion` sem subcomando abre a janela com o núcleo no mesmo processo; `orion serve` só existe
        # com a feature `http` (fora do produto) e o antigo `orion-app.exe` não existe mais.
        self.app = iniciar(self.ctx["app"], self.env)
        self.win = esperar_janela(r"Orion", 60)
        foco(self.win)
        return self.win

    def login(self):
        a = perfil.admin()
        foco(self.win)
        atalho("^a", 0.2)
        digitar(a["usuario"])
        atalho("{TAB}", 0.2)
        digitar(a["senha"])
        atalho("{ENTER}", 2.5)

    def fechar(self):
        encerrar(self.app)

    def janela(self):
        self.win = esperar_janela(r"Orion", 10)
        foco(self.win)
        return self.win


def sessao_logada(ctx, tag="geral") -> Orion:
    o = Orion(ctx, tag)
    o.abrir()
    o.login()
    return o


__all__ = ["Orion", "sessao_logada", "A", "janela_existe"]
