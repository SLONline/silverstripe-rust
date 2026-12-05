<?php
// Which of the code points in the file (Common/Inherited with script extensions in the Rust ICU data) PHP's ICU
// treats as Common: Spoofchecker (SINGLE_SCRIPT) finds no mix with a letter of any of four scripts. Prints them,
// one per line (for crates/egulias/email-validator/src/validation/extra/spoofchecker.rs, ICU57_COMMON).
$c = new Spoofchecker();
$c->setChecks(Spoofchecker::SINGLE_SCRIPT);
foreach (file($argv[1], FILE_IGNORE_NEW_LINES) as $cp) {
    $ch = mb_chr((int) $cp, 'UTF-8');
    $common = true;
    foreach (['жж', 'กก', 'աա', 'ሀሀ'] as $probe) {
        if ($c->isSuspicious($probe . $ch)) {
            $common = false;
            break;
        }
    }
    if ($common) {
        echo $cp, "\n";
    }
}
