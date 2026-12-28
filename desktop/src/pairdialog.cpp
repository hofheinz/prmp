#include "pairdialog.h"

#include "player.h"

#include <KLocalizedString>
#include <KMessageBox>
#include <KMessageWidget>

#include <QDialogButtonBox>
#include <QFormLayout>
#include <QLabel>
#include <QLineEdit>
#include <QPushButton>
#include <QSpinBox>
#include <QSysInfo>
#include <QUrlQuery>
#include <QVBoxLayout>

using namespace Qt::StringLiterals;

std::optional<PairingLink> PairingLink::of(const QString &text)
{
    // Pasted behind an address, or copied over two lines of a terminal.
    const auto link = text.simplified().remove(u' ');
    const QUrl u(link.sliced(std::max(0, int(link.lastIndexOf("prmp:"_L1)))));
    if (u.scheme() != u"prmp" || u.host() != u"pair") {
        return std::nullopt;
    }
    const QUrlQuery q(u);
    const auto value = [&q](const QString &k) {
        return q.queryItemValue(k, QUrl::FullyDecoded);
    };
    PairingLink l{value(u"h"_s), value(u"p"_s).toInt(), value(u"fp"_s).toLower(), value(u"c"_s)};
    // The code is complete, too: someone may be typing all this.
    if (l.host.isEmpty() || l.port < 1 || l.port > 65535 || l.fingerprint.size() != 64 || l.code.size() < 10) {
        return std::nullopt;
    }
    return l;
}

QString shortFingerprint(const QString &fingerprint)
{
    QStringList groups;
    for (int n = 0; n + 4 <= 32 && n + 4 <= fingerprint.size(); n += 4) {
        groups.append(fingerprint.mid(n, 4).toUpper());
    }
    return groups.join(u' ');
}

PairDialog::PairDialog(QWidget *parent)
    : QDialog(parent)
{
    setWindowTitle(i18nc("@title:window", "Pair with the player"));
    auto *all = new QVBoxLayout(this);
    m_message = new KMessageWidget;
    m_message->setWordWrap(true);
    m_message->setMessageType(KMessageWidget::Error);
    m_message->hide();
    all->addWidget(m_message);
    auto *text = new QLabel(i18nc("@info", "Run “prmpctl pair” on the player and enter here what it shows. Or paste the link from there into the first field."));
    text->setWordWrap(true);
    all->addWidget(text);

    auto *form = new QFormLayout;
    m_address = new QLineEdit;
    m_address->setMinimumWidth(360);
    m_port = new QSpinBox;
    m_port->setRange(1, 65535);
    m_port->setGroupSeparatorShown(false);
    m_port->setValue(7443);
    m_code = new QLineEdit;
    m_name = new QLineEdit(QSysInfo::machineHostName());
    form->addRow(i18nc("@label:textbox", "Address or link:"), m_address);
    form->addRow(i18nc("@label:spinbox of a network address", "Port:"), m_port);
    form->addRow(i18nc("@label:textbox for pairing", "Code:"), m_code);
    form->addRow(i18nc("@label:textbox", "Name of this computer:"), m_name);
    all->addLayout(form);

    auto *buttons = new QDialogButtonBox(QDialogButtonBox::Cancel);
    m_go = buttons->addButton(i18nc("@action:button", "Pair"), QDialogButtonBox::AcceptRole);
    m_go->setIcon(QIcon::fromTheme(u"network-connect"_s));
    // The return key pairs, or does nothing yet.
    m_go->setDefault(true);
    buttons->button(QDialogButtonBox::Cancel)->setAutoDefault(false);
    all->addWidget(buttons);

    // What it is paired with until now, but for the code.
    if (const auto before = Settings::pairing(); !before.host.isEmpty()) {
        m_address->setText(before.host);
        m_address->selectAll();
        m_port->setValue(before.port);
    }
    connect(m_address, &QLineEdit::textChanged, this, [this](const QString &text) {
        m_fingerprint.clear();
        if (const auto l = PairingLink::of(text)) {
            m_address->setText(l->host);
            m_port->setValue(l->port);
            m_code->setText(l->code);
            m_fingerprint = l->fingerprint;
        }
        changed();
    });
    connect(m_port, &QSpinBox::valueChanged, this, [this] {
        m_fingerprint.clear();
    });
    connect(m_code, &QLineEdit::textChanged, this, &PairDialog::changed);
    connect(m_name, &QLineEdit::textChanged, this, &PairDialog::changed);
    connect(buttons, &QDialogButtonBox::rejected, this, &QDialog::reject);
    connect(buttons, &QDialogButtonBox::accepted, this, &PairDialog::look);
    changed();
}

void PairDialog::changed()
{
    const auto filled = [](const QLineEdit *e) {
        return !e->text().trimmed().isEmpty();
    };
    m_go->setEnabled(!m_stranger && filled(m_address) && filled(m_code) && filled(m_name));
}

/// Find out who answers there, and have that compared.
void PairDialog::look()
{
    m_message->animatedHide();
    m_stranger = new Stranger(m_address->text().trimmed(), m_port->value(), this);
    changed();
    m_stranger->look([this](const QString &fingerprint, const Answer &a) {
        if (fingerprint.isEmpty()) {
            failed(a.status ? a.text() : i18nc("@info", "No player answers at this address."));
            return;
        }
        if (!m_fingerprint.isEmpty()) {
            if (fingerprint == m_fingerprint) {
                pair(fingerprint);
            } else {
                failed(i18nc("@info", "Another player answers at this address than the one the link is from."));
            }
            return;
        }
        const auto text = xi18nc("@info", "<para>Compare this fingerprint with the one “prmpctl pair” shows on the player:</para><para><resource>%1</resource></para>", shortFingerprint(fingerprint));
        const auto answer = KMessageBox::questionTwoActions(this,
                                                            text,
                                                            i18nc("@title:window", "Is this the player?"),
                                                            KGuiItem(i18nc("@action:button two fingerprints", "They Are the Same"), u"dialog-ok"_s),
                                                            KStandardGuiItem::cancel());
        if (answer == KMessageBox::PrimaryAction) {
            pair(fingerprint);
        } else {
            m_stranger->deleteLater();
            m_stranger = nullptr;
            changed();
        }
    });
}

void PairDialog::pair(const QString &fingerprint)
{
    m_stranger->pair(fingerprint, m_code->text().trimmed(), m_name->text().trimmed(), [this, fingerprint](const Answer &a) {
        const auto token = a.json[u"token"].toString();
        if (!a.ok() || token.isEmpty()) {
            failed(a.text());
            return;
        }
        Settings::setPairing({m_address->text().trimmed(), m_port->value(), fingerprint, token});
        accept();
    });
}

void PairDialog::failed(const QString &why)
{
    m_stranger->deleteLater();
    m_stranger = nullptr;
    m_message->setText(why.toHtmlEscaped());
    m_message->animatedShow();
    changed();
}
