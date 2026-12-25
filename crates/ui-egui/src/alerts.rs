//! What CleanCraft says when it speaks up by itself.
use crate::i18n::{fill, tr};
use crate::pages::Page;
use buton3d::pages::size_text;
use cleancraft_engine::Alert;

/// A title and a line below it.
pub fn text(alert: &Alert) -> [String; 2] {
    match alert {
        Alert::Reminder(days) => [
            tr("Time to look after your Mac").to_owned(),
            fill("The last cleanup was {} days ago. A Smart Care scan takes less than a minute.", &[&days.to_string()]),
        ],
        Alert::Wipe => [tr("Time to wipe your screen").to_owned(), tr("The Screen Wipe Mode locks the keyboard while you clean.").to_owned()],
        Alert::LowDisk(free) => [tr("Your disk is almost full").to_owned(), fill("Only {} are left. See what can go.", &[&size_text(*free)])],
        Alert::FailingDisk => [tr("Your disk is failing").to_owned(), tr("It says so itself. Back up your files now, and have the disk replaced.").to_owned()],
        Alert::FullTrash(bytes) => [tr("The Trash is large").to_owned(), fill("{} wait there. Emptying it frees the space.", &[&size_text(*bytes)])],
        Alert::ShortMemory => [tr("Memory is running short").to_owned(), tr("Your Mac may get slow. See which apps take the most.").to_owned()],
        Alert::AppInTrash(name) => {
            [fill("{} left files behind", &[name]), tr("The app is in the Trash, but its files are still here. See what can go with it.").to_owned()]
        }
        Alert::DeviceBattery(name, charge) => [fill("{} is running empty", &[name]), fill("{}% are left. Charge it soon.", &[&charge.to_string()])],
        Alert::NewDrive(name) => [fill("{} is connected", &[name]), tr("See what is on it with the Disk Map.").to_owned()],
        Alert::FullDrive(name, free) => {
            [fill("{} is almost full", &[name]), fill("Only {} are left on it. The Disk Map shows what is large.", &[&size_text(*free)])]
        }
        Alert::GreedyApp(name, memory) => {
            [fill("{} takes a lot of memory", &[name]), fill("It holds {}. Quitting it or opening it again frees that.", &[&size_text(*memory)])]
        }
        Alert::BusyApp(name, load) => [
            fill("{} keeps your Mac busy", &[name]),
            fill("It works in the background and takes {}% of a processor core. Quit it if it isn't doing something for you.", &[&load.to_string()]),
        ],
        Alert::Threat(name, file) => {
            let file = file.file_name().unwrap_or_default().to_string_lossy();
            [tr("Malware found!").to_owned(), fill("{} is known as {}. Don't open it. Protection removes it.", &[&file, name])]
        }
    }
}

/// Where to go when somebody answers.
pub fn page(alert: &Alert) -> Page {
    match alert {
        Alert::Reminder(_) => Page::SmartCare,
        Alert::Wipe => Page::Tools,
        Alert::DeviceBattery(..) => Page::SmartCare,
        Alert::LowDisk(_) | Alert::FullTrash(_) => Page::Cleanup,
        Alert::FailingDisk | Alert::NewDrive(_) | Alert::FullDrive(..) => Page::DiskMap,
        Alert::ShortMemory | Alert::GreedyApp(..) | Alert::BusyApp(..) => Page::Performance,
        Alert::AppInTrash(_) => Page::Applications,
        Alert::Threat(..) => Page::Protection,
    }
}
