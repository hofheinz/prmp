// The tutorials: one for each thing people do with their photos, step by step,
// beside the window they are about.

#pragma once

#include <QSet>
#include <QWidget>

#include <functional>

class QLabel;
class QProgressBar;
class QPushButton;
class QStackedWidget;
class QVBoxLayout;
class QVariantAnimation;

struct Step {
    QString title;
    QString html;
    /// What “Show Me” points at: see Window::pointAt(); empty: nothing.
    QString show;
    /// What the user does in this step: see Tutorials::did(); empty: only
    /// something to read.
    QString does;
};

struct Tutorial {
    QString id;
    QString icon;
    QString title;
    QString about;
    QList<Step> steps;

    static QList<Tutorial> all();
};

/// The panel at the right of the window: the list of them, or the step of one.
class Tutorials : public QWidget
{
    Q_OBJECT

public:
    /// `holds`: whether something a step asks for is so already, such as that
    /// a card is there.
    explicit Tutorials(std::function<bool(const QString &)> holds, QWidget *parent = nullptr);

    /// The list of them.
    void showList();
    void begin(const QString &id);
    /// The user did something; the step that asks for it is done.
    void did(const QString &what);

Q_SIGNALS:
    void pointWanted(const QString &what);
    void closed();

private:
    void fillList();
    void showStep(int step);

    std::function<bool(const QString &)> m_holds;
    QList<Tutorial> m_all;
    const Tutorial *m_now = nullptr;
    int m_step = 0;

    QStackedWidget *m_pages;
    QVBoxLayout *m_list;
    QLabel *m_name;
    QLabel *m_count;
    QProgressBar *m_progress;
    QLabel *m_title;
    QLabel *m_text;
    QPushButton *m_point;
    QWidget *m_done;
    QPushButton *m_back;
    QPushButton *m_next;
};

/// A frame around something in the window, for a few seconds.
class Pointer : public QWidget
{
    Q_OBJECT

public:
    explicit Pointer(QWidget *window);

    /// `at` in the window's coordinates.
    void point(const QRect &at);

protected:
    void paintEvent(QPaintEvent *e) override;

private:
    QVariantAnimation *m_beat;
    QRect m_at;
};
