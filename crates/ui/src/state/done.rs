//! What a background job brought back. `App` carries out any commands that result.

use super::*;

impl State {
    pub fn on_done(&mut self, done: Done) -> Vec<Command> {
        let now = Instant::now();
        match done {
            Done::Results(generation, result) => self.on_results(generation, result),
            Done::Located(result) => {
                if let Some(problem) = self.places.on_located(result, now) {
                    self.say(problem);
                }
            }
            Done::Weather(key, result) => self.places.on_weather(key, result, now),
            Done::Town(key, result) => {
                if self.places.on_town(key, result, now) {
                    return vec![Command::SaveTowns];
                }
            }
            Done::IndexProgress(count) => self.on_index_progress(count),
            Done::Index(index) => return self.on_index(*index),
            Done::IndexFailed(error) => self.on_index_failed(&error),
            Done::FfmpegProgress(percent) => return self.on_ffmpeg(Ffmpeg::Downloading(percent)),
            Done::Ffmpeg(Ok(path)) => {
                let mut commands = vec![Command::SetFfmpeg(path)];
                commands.extend(self.on_ffmpeg(Ffmpeg::Ready));
                return commands;
            }
            Done::Ffmpeg(Err(error)) => return self.on_ffmpeg(Ffmpeg::Missing(error)),
        }
        Vec::new()
    }
}
