#!/usr/bin/env bash
# Scénarios QEMU de la `std` de Pyrite : un programme d'exemple, construit
# pour x86_64-unknown-silex (scripts/std.sh), est embarqué dans une image
# de Basalte (manifeste essais/<scénario>.silex) et démarré sous QEMU, avec
# KVM s'il est là, sinon (ou avec --sans-kvm) en émulation pure.
#
# - `std-hello` (exemples/hello) : ses quatre lignes au journal du noyau,
#   signées `std:`, puis `init: all checks passed` (fin avec 0) ; QEMU
#   sort avec 33 (arrêt réussi par le port de test de Basalte).
# - `std-panique` (exemples/panique) : la ligne d'avant la panique, le
#   message de panique, puis `init: check std failed` (fin par `abort`) ;
#   jamais la ligne d'après ; QEMU sort avec 35 (arrêt en échec).
#
# L'image et la partition de démarrage sont faites par les commandes de
# Basalte (`cargo xtask image`, `cargo xtask esp`) dans la copie épinglée
# target/basalte : `init`, le noyau et le chargeur sont ceux de la même
# révision que `basalte-sys`. Noyau livré, sans appels de développement.
#
# Usage : scripts/scenario.sh <std-hello|std-panique> [--sans-kvm]
# Commande lourde : sur une machine partagée, à lancer sous un plafond de
# mémoire.
set -euo pipefail
cd "$(dirname "$0")/.."
root="$PWD"

name="${1:?usage : scripts/scenario.sh <std-hello|std-panique> [--sans-kvm]}"
kvm=1
[[ "${2:-}" == "--sans-kvm" ]] && kvm=0
[[ -w /dev/kvm ]] || kvm=0

case "$name" in
    std-hello)
        program=exemples/hello
        expected=(
            "std: hello from std"
            "std: 1 + 2 + ... + 100 = 5050 (100 values on the heap)"
            "std: unsupported: fs thread args env"
            "std: bye"
            "init: all checks passed"
        )
        refused=()
        exit_expected=33
        ;;
    std-panique)
        program=exemples/panique
        expected=(
            "std: before the panic"
            "std: thread 'main' (1) panicked at src/main.rs:"
            "std: on purpose"
            "init: check std failed"
        )
        refused=("std: after the panic")
        exit_expected=35
        ;;
    *)
        echo "scénario inconnu : $name" >&2
        exit 1
        ;;
esac

scripts/std.sh "$program"
scripts/basalte.sh --build

elf="$root/target/exemples/x86_64-unknown-silex/release/$name"
work="$root/target/essai/$name"
rm -rf "$work"
mkdir -p "$work/esp"
(
    cd target/basalte
    cargo xtask image --manifest "$root/essais/$name.silex" \
        --program "$name=$elf" --out "$work/boot.img"
    cargo xtask esp --loader target/run/esp/EFI/BOOT/BOOTX64.EFI \
        --image "$work/boot.img" --out "$work/esp"
)

code="${PYRITE_OVMF_CODE:-/usr/share/edk2/x64/OVMF_CODE.4m.fd}"
vars="${PYRITE_OVMF_VARS:-/usr/share/edk2/x64/OVMF_VARS.4m.fd}"
[[ -f "$code" && -f "$vars" ]] || {
    echo "OVMF introuvable (PYRITE_OVMF_CODE, PYRITE_OVMF_VARS)" >&2
    exit 1
}
cp "$vars" "$work/ovmf-vars.fd"
if ((kvm)); then
    # APIC local émulé par QEMU sous KVM (constat de l'assemblage : sinon
    # un processeur endormi par `hlt` n'est parfois pas réveillé).
    accel=(-machine q35,kernel-irqchip=split -cpu host,la57=off -accel kvm)
    mode="avec KVM"
else
    accel=(-machine q35 -cpu max,la57=off)
    mode="sans KVM"
fi
serial="$work/serie.log"
status=0
timeout 180 qemu-system-x86_64 "${accel[@]}" -m 256M -smp 1 \
    -drive "if=pflash,format=raw,readonly=on,file=$code" \
    -drive "if=pflash,format=raw,file=$work/ovmf-vars.fd" \
    -drive "format=raw,file=fat:rw:$work/esp" \
    -serial "file:$serial" \
    -device isa-debug-exit,iobase=0xf4,iosize=0x04 \
    -no-reboot -display none -monitor none -net none || status=$?

# Journal relu borné : un programme qui écrirait sans fin n'emplit rien.
[[ -f "$serial" && ! -L "$serial" ]] || {
    echo "journal série absent : $serial" >&2
    exit 1
}
log="$(head -c 1048576 "$serial")"
failed=0
for line in "${expected[@]}"; do
    if ! grep -qF -- "$line" <<<"$log"; then
        echo "absent du journal : $line" >&2
        failed=1
    fi
done
for line in "${refused[@]}"; do
    if grep -qF -- "$line" <<<"$log"; then
        echo "interdit au journal : $line" >&2
        failed=1
    fi
done
if ((status != exit_expected)); then
    echo "QEMU a fini avec $status ($exit_expected attendu)" >&2
    failed=1
fi
if ((failed)); then
    echo "--- fin du journal ($serial)" >&2
    tail -n 30 <<<"$log" >&2
    echo "$name ($mode) : ÉCHEC" >&2
    exit 1
fi
echo "$name ($mode) : réussi"
