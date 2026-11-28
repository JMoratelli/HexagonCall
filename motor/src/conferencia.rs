//! A conferencia a tres, misturada aqui (pedido de 28/11): sem ConfBridge no
//! PBX, as duas ligacoes atendidas viram uma conversa so. O microfone vai para
//! as duas; o que chega de cada uma vai para a outra e para o alto-falante.
//!
//! Cada ligacao tem o seu laco de audio, de 20 em 20 ms, que le a fonte e
//! escreve no destino no mesmo tique. A mesa liga os dois lacos por filas
//! curtas: a perna A le o microfone (e deixa uma copia para a B) e toca no
//! alto-falante (somando o que a B ouviu); a B so troca pelas filas. Quando uma
//! perna acaba, quem usa troca o audio da que sobrou de volta para o normal.

use crate::midia::{Destino, Fonte, Quadro};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

/// No maximo 5 quadros (100 ms) esperando numa fila: os dois lacos andam no
/// mesmo passo, e o que sobrar e atraso que so cresceria.
const FOLGA: usize = 5;

/// O audio de uma perna: o que vai para a ligacao e o que vem dela.
pub type Perna = (Box<dyn Fonte>, Box<dyn Destino>);

/// O que se muda na mesa com a conferencia andando.
#[derive(Clone, Default)]
pub struct Controle {
    mudo: Arc<AtomicBool>,
}

impl Controle {
    /// O mudo da conferencia cala so o microfone: as duas pernas continuam se
    /// ouvindo (o mudo de cada ligacao calaria tambem a voz da outra).
    pub fn mudo(&self, sim: bool) {
        self.mudo.store(sim, Ordering::Relaxed);
    }
}

#[derive(Default)]
struct Filas {
    /// O microfone, para a perna B mandar.
    mic_para_b: VecDeque<Quadro>,
    /// O que chegou da A, para a B mandar.
    de_a: VecDeque<Quadro>,
    /// O que chegou da B, para a A mandar.
    de_b: VecDeque<Quadro>,
    /// O que chegou da B, para tocar junto com a A.
    b_para_tocar: VecDeque<Quadro>,
}

type Mesa = Arc<Mutex<Filas>>;

/// Monta a mesa com o microfone e o alto-falante; devolve o audio de cada
/// perna, para trocar nas duas ligacoes (`Ua::troca_fonte` e `troca_destino`),
/// e o controle do mudo.
pub fn monta(
    microfone: Box<dyn Fonte>,
    alto_falante: Box<dyn Destino>,
) -> (Perna, Perna, Controle) {
    let mesa: Mesa = Arc::default();
    let controle = Controle::default();
    let a: Perna = (
        Box::new(FonteA {
            microfone,
            mudo: Arc::clone(&controle.mudo),
            mesa: Arc::clone(&mesa),
        }),
        Box::new(DestinoA {
            alto_falante,
            mesa: Arc::clone(&mesa),
        }),
    );
    let b: Perna = (
        Box::new(FonteB {
            mesa: Arc::clone(&mesa),
        }),
        Box::new(DestinoB { mesa }),
    );
    (a, b, controle)
}

fn poe(fila: &mut VecDeque<Quadro>, quadro: &Quadro) {
    if fila.len() >= FOLGA {
        fila.pop_front();
    }
    fila.push_back(*quadro);
}

/// Soma o quadro da fila (se houver) no `quadro`, sem estourar.
fn soma(quadro: &mut Quadro, fila: &mut VecDeque<Quadro>) {
    if let Some(outro) = fila.pop_front() {
        for (a, b) in quadro.iter_mut().zip(outro) {
            *a = a.saturating_add(b);
        }
    }
}

struct FonteA {
    microfone: Box<dyn Fonte>,
    mudo: Arc<AtomicBool>,
    mesa: Mesa,
}

impl Fonte for FonteA {
    fn le(&mut self, quadro: &mut Quadro) -> bool {
        // O microfone e lido mesmo no mudo: a fila dele nao pode encher.
        if !self.microfone.le(quadro) || self.mudo.load(Ordering::Relaxed) {
            quadro.fill(0);
        }
        if let Ok(mut f) = self.mesa.lock() {
            poe(&mut f.mic_para_b, quadro);
            soma(quadro, &mut f.de_b);
        }
        true
    }
}

struct FonteB {
    mesa: Mesa,
}

impl Fonte for FonteB {
    fn le(&mut self, quadro: &mut Quadro) -> bool {
        quadro.fill(0);
        if let Ok(mut f) = self.mesa.lock() {
            if let Some(mic) = f.mic_para_b.pop_front() {
                *quadro = mic;
            }
            soma(quadro, &mut f.de_a);
        }
        true
    }
}

struct DestinoA {
    alto_falante: Box<dyn Destino>,
    mesa: Mesa,
}

impl Destino for DestinoA {
    fn escreve(&mut self, quadro: &Quadro) {
        let mut tocar = *quadro;
        if let Ok(mut f) = self.mesa.lock() {
            poe(&mut f.de_a, quadro);
            soma(&mut tocar, &mut f.b_para_tocar);
        }
        self.alto_falante.escreve(&tocar);
    }

    fn fim(&mut self) {
        self.alto_falante.fim();
    }
}

struct DestinoB {
    mesa: Mesa,
}

impl Destino for DestinoB {
    fn escreve(&mut self, quadro: &Quadro) {
        if let Ok(mut f) = self.mesa.lock() {
            poe(&mut f.de_b, quadro);
            poe(&mut f.b_para_tocar, quadro);
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::midia::AMOSTRAS;

    /// Uma fonte que da sempre o mesmo valor.
    struct Constante(i16);
    impl Fonte for Constante {
        fn le(&mut self, quadro: &mut Quadro) -> bool {
            quadro.fill(self.0);
            true
        }
    }

    /// Um destino que guarda o primeiro valor de cada quadro.
    #[derive(Clone, Default)]
    struct Guarda(Arc<Mutex<Vec<i16>>>);
    impl Destino for Guarda {
        fn escreve(&mut self, quadro: &Quadro) {
            self.0.lock().unwrap().push(quadro[0]);
        }
    }

    fn quadro(v: i16) -> Quadro {
        [v; AMOSTRAS]
    }

    #[test]
    fn o_microfone_vai_para_as_duas_e_cada_uma_ouve_a_outra() {
        let tocado = Guarda::default();
        let ((mut fa, mut da), (mut fb, mut db), _) =
            monta(Box::new(Constante(100)), Box::new(tocado.clone()));
        let (mut qa, mut qb) = (quadro(0), quadro(0));
        // Um tique de cada perna: chega 20 da A e 3 da B.
        fa.le(&mut qa);
        da.escreve(&quadro(20));
        fb.le(&mut qb);
        db.escreve(&quadro(3));
        // A A mandou so o microfone (a B ainda nao tinha falado); a B mandou o
        // microfone e o que a A disse.
        assert_eq!((qa[0], qb[0]), (100, 120));
        // No tique seguinte a A manda o microfone e o que a B disse.
        fa.le(&mut qa);
        assert_eq!(qa[0], 103);
        // O alto-falante toca a A e, no tique seguinte, a A com a B.
        da.escreve(&quadro(20));
        assert_eq!(*tocado.0.lock().unwrap(), vec![20, 23]);
    }

    #[test]
    fn sem_a_outra_perna_vai_so_o_microfone_e_a_fila_nao_cresce() {
        let ((mut fa, _da), _, _) = monta(Box::new(Constante(7)), Box::new(Guarda::default()));
        let mut q = quadro(0);
        for _ in 0..50 {
            assert!(fa.le(&mut q));
            assert_eq!(q[0], 7);
        }
    }

    #[test]
    fn a_soma_nao_estoura() {
        let ((mut fa, _), (_, mut db), _) =
            monta(Box::new(Constante(30_000)), Box::new(Guarda::default()));
        db.escreve(&quadro(30_000));
        let mut q = quadro(0);
        fa.le(&mut q);
        assert_eq!(q[0], i16::MAX);
    }

    #[test]
    fn o_mudo_cala_so_o_microfone() {
        let ((mut fa, _), (mut fb, mut db), controle) =
            monta(Box::new(Constante(100)), Box::new(Guarda::default()));
        controle.mudo(true);
        db.escreve(&quadro(5));
        let (mut qa, mut qb) = (quadro(0), quadro(0));
        fa.le(&mut qa);
        fb.le(&mut qb);
        // A A recebe a voz da B, sem o microfone; a B nao recebe o microfone.
        assert_eq!((qa[0], qb[0]), (5, 0));
    }
}
